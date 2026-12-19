//! Optional DLC geometry, in the main rig's local bone coordinates. No skeleton,
//! animation, or bone index from a package is passed through to Spine.
use super::*;
mod projection;

pub(crate) type Shapes = HashMap<String, HashMap<String, Shape>>;
type Influence = (String, f32, f32, f32);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Shape {
    Fit {
        base: String,
        offsets: Vec<Vec<(String, f32, f32)>>,
        uv: Vec<f32>,
    },
    Region([f32; 7]),
    Mesh {
        uv: Vec<f32>,
        triangles: Vec<u16>,
        vertices: Vec<Vec<Influence>>,
    },
}

impl Shape {
    pub(crate) fn valid(&self) -> bool {
        match self {
            Self::Fit { base, offsets, uv } => {
                matches!(
                    base.as_str(),
                    "body_template" | "dress_template" | "sleeve_long_template"
                ) && (3..=512).contains(&offsets.len())
                    && uv.len() == 2 * offsets.len()
                    && uv.iter().all(|n| n.abs() <= 1.)
                    && offsets.iter().all(|v| {
                        (1..=16).contains(&v.len())
                            && v.iter().all(|(_, x, y)| x.abs() <= 512. && y.abs() <= 512.)
                    })
            }
            Self::Region(values) => {
                values.iter().all(|n| n.abs() <= 2048.)
                    && values[3..5].iter().all(|n| n.abs() <= 8.)
                    && values[5..].iter().all(|n| *n > 0.)
            }
            Self::Mesh {
                uv,
                triangles,
                vertices,
            } => {
                (3..=512).contains(&vertices.len())
                    && uv.len() == 2 * vertices.len()
                    && uv.iter().all(|n| n.abs() <= 2.)
                    && (3..=3072).contains(&triangles.len())
                    && triangles.len().is_multiple_of(3)
                    && triangles.iter().all(|&n| usize::from(n) < vertices.len())
                    && vertices.iter().all(|v| {
                        (1..=16).contains(&v.len())
                            && v.iter().all(|(bone, x, y, w)| {
                                !bone.is_empty()
                                    && bone.len() <= 64
                                    && x.abs() <= 2048.
                                    && y.abs() <= 2048.
                                    && (0.0..=1.001).contains(w)
                            })
                            && (v.iter().map(|i| i.3).sum::<f32>() - 1.).abs() < 0.02
                    })
            }
        }
    }

    pub(super) fn attach(
        &self,
        data: &SkeletonData,
        skin: &mut Skin,
        slot: i32,
        name: &CString,
        region: *mut spAtlasRegion,
    ) -> Result<(), String> {
        // The package validator checks every array length and triangle before
        // publication. Resolve bone names on the current skeleton before allocation.
        let copy: *mut spAttachment = match self {
            Self::Fit { base, offsets, uv } => unsafe {
                let source = data.find_skin("default").ok_or("Missing default skin")?;
                let key = CString::new(base.as_str()).map_err(|e| e.to_string())?;
                let original = spSkin_getAttachment(source.c_ptr(), slot, key.as_ptr());
                if original.is_null() || (*original).type_0 != SP_ATTACHMENT_MESH {
                    return Err(format!("Missing mesh {base} in slot {slot}"));
                }
                let mesh = &*original.cast::<spMeshAttachment>();
                if !mesh.parentMesh.is_null()
                    || mesh.super_0.worldVerticesLength as usize != uv.len()
                {
                    return Err(format!("Incompatible mesh {base} in slot {slot}"));
                }
                // spAttachment_copy deep-copies a non-linked mesh. Its original
                // deform buffer layout must survive: 4.2 reordered influences,
                // added shoulder controls, and made the left forearm unweighted.
                let a = spAttachment_copy(original).cast::<spMeshAttachment>();
                let v = &mut (*a).super_0;
                v.timelineAttachment = mesh.super_0.timelineAttachment;
                let mut bones = v.bones;
                let mut coords = v.vertices;
                for vertex in offsets {
                    let count = if bones.is_null() {
                        1
                    } else {
                        let n = *bones;
                        bones = bones.add(1);
                        n
                    };
                    for _ in 0..count {
                        let offset = if bones.is_null() {
                            &vertex[0]
                        } else {
                            let bone = data.bones().nth(*bones as usize).unwrap();
                            bones = bones.add(1);
                            vertex
                                .iter()
                                .find(|(id, _, _)| id == bone.name())
                                .unwrap_or(&vertex[0])
                        };
                        *coords += offset.1;
                        *coords.add(1) += offset.2;
                        coords = coords.add(if bones.is_null() { 2 } else { 3 });
                    }
                }
                for (i, delta) in uv.iter().enumerate() {
                    let u = &mut *(*a).regionUVs.add(i);
                    *u = (*u + delta).clamp(0., 1.);
                }
                (*a).region = region.cast();
                (*a).rendererObject = region.cast();
                spMeshAttachment_updateRegion(a);
                a.cast()
            },
            Self::Region([rotation, x, y, sx, sy, width, height]) => unsafe {
                let a = spRegionAttachment_create(name.as_ptr());
                (*a).path = spine_copy(name.as_bytes_with_nul()).cast();
                (*a).rotation = *rotation;
                (*a).x = *x;
                (*a).y = *y;
                (*a).scaleX = *sx;
                (*a).scaleY = *sy;
                (*a).width = *width;
                (*a).height = *height;
                (*a).region = region.cast();
                (*a).rendererObject = region.cast();
                spRegionAttachment_updateRegion(a);
                a.cast()
            },
            Self::Mesh {
                uv,
                triangles,
                vertices,
            } => {
                let mut bones = Vec::new();
                let mut coords = Vec::new();
                for vertex in vertices {
                    bones.push(vertex.len() as i32);
                    for (bone, x, y, w) in vertex {
                        let b = data
                            .find_bone(bone)
                            .ok_or_else(|| format!("Missing cosmetic bone {bone}"))?;
                        bones.push(b.index() as i32);
                        coords.extend([*x, *y, *w]);
                    }
                }
                let projection = projection::build(data, slot, &bones, &coords)?;
                // SAFETY: all arrays have been validated, and each buffer is
                // copied into storage released by Spine's mesh destructor.
                unsafe {
                    let a = spMeshAttachment_create(name.as_ptr());
                    (*a).path = spine_copy(name.as_bytes_with_nul()).cast();
                    (*a).super_0.bonesCount = bones.len() as i32;
                    (*a).super_0.bones = spine_copy(&bones);
                    (*a).super_0.verticesCount = coords.len() as i32;
                    (*a).super_0.vertices = spine_copy(&coords);
                    (*a).super_0.worldVerticesLength = uv.len() as i32;
                    if let Some((owner, samples)) = projection {
                        (*a).super_0.timelineAttachment = owner;
                        (*a).deformSamples = spine_copy(&samples);
                    }
                    (*a).regionUVs = spine_copy(uv);
                    (*a).trianglesCount = triangles.len() as i32;
                    (*a).triangles = spine_copy(triangles);
                    (*a).region = region.cast();
                    (*a).rendererObject = region.cast();
                    spMeshAttachment_updateRegion(a);
                    a.cast()
                }
            }
        };
        unsafe { spSkin_setAttachment(skin.c_ptr(), slot, name.as_ptr(), copy) };
        Ok(())
    }
}

// Spine's attachment destructor owns these buffers and uses its own allocator.
unsafe fn spine_copy<T: Copy>(values: &[T]) -> *mut T {
    unsafe {
        let p = _spMalloc(
            std::mem::size_of_val(values) as _,
            c"dlc".as_ptr(),
            line!() as _,
        )
        .cast::<T>();
        if p.is_null() {
            std::alloc::handle_alloc_error(std::alloc::Layout::for_value(values));
        }
        p.copy_from_nonoverlapping(values.as_ptr(), values.len());
        p
    }
}
