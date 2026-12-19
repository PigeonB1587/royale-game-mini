//! Transfer relative deform keys to a differently cut, weighted garment.
//! Setup positions and deltas are bone-local, so never mix different bones.
use super::*;

type Projection = (*mut spAttachment, Vec<DeformSample>);

fn influences(mut bones: &[i32]) -> impl Iterator<Item = i32> + '_ {
    std::iter::from_fn(move || {
        let (&n, rest) = bones.split_first()?;
        let (group, tail) = rest.split_at(n as usize);
        bones = tail;
        Some(group.iter().copied())
    })
    .flatten()
}

pub(super) fn build(
    data: &SkeletonData,
    slot: i32,
    bones: &[i32],
    coords: &[f32],
) -> Result<Option<Projection>, String> {
    let slot_data = data
        .slots()
        .nth(slot as usize)
        .ok_or("Missing cosmetic slot")?;
    let template = match slot_data.name() {
        "costumes_body" | "costumes_body_back" => c"body_template",
        "costumes_dress" | "costumes_coat_back" => c"dress_template",
        "costumes_L_sleeve" | "costumes_R_sleeve" | "costumes_R_sleeve_front" => {
            c"sleeve_long_template"
        }
        _ => return Ok(None),
    };
    let skin = data.find_skin("default").ok_or("Missing default skin")?;
    // SAFETY: the built-in skeleton owns this weighted template and outlives
    // the skin. The package supplies no pointers, bone indices or sample indices.
    let (owner, source_bones, source_coords) = unsafe {
        let a = spSkin_getAttachment(skin.c_ptr(), slot, template.as_ptr());
        if a.is_null() || (*a).type_0 != SP_ATTACHMENT_MESH {
            return Err(format!("Missing {template:?} in {}", slot_data.name()));
        }
        let v = &*a.cast::<spVertexAttachment>();
        if v.bones.is_null() || v.timelineAttachment != a || v.verticesCount <= 0 {
            return Err(format!(
                "Expected a weighted timeline owner in {}",
                slot_data.name()
            ));
        }
        (
            a,
            std::slice::from_raw_parts(v.bones, v.bonesCount as usize),
            std::slice::from_raw_parts(v.vertices, v.verticesCount as usize),
        )
    };
    let mut points: HashMap<_, Vec<_>> = HashMap::new();
    for (i, (bone, xyz)) in influences(source_bones)
        .zip(source_coords.as_chunks::<3>().0)
        .enumerate()
    {
        points
            .entry(bone)
            .or_default()
            .push((i * 2, xyz[0], xyz[1]));
    }
    let samples: Vec<_> = influences(bones)
        .zip(coords.as_chunks::<3>().0)
        .map(|(bone, xyz)| {
            points
                .get(&bone)
                .map_or_else(DeformSample::default, |p| nearest(p, xyz[0], xyz[1]))
        })
        .collect();
    if samples.len() * 3 != coords.len() {
        return Err("Invalid cosmetic influence layout".into());
    }
    Ok(Some((owner, samples)))
}

// Inverse squared distance over the nearest three controls. Exact matches
// get the original key; legacy-only controls keep their skeletal motion.
fn nearest(points: &[(usize, f32, f32)], x: f32, y: f32) -> DeformSample {
    let mut best = [(f32::INFINITY, 0); 3];
    for &(offset, px, py) in points {
        let d = (x - px).powi(2) + (y - py).powi(2);
        if d < best[2].0 {
            best[2] = (d, offset);
            best.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        }
    }
    let weights = best.map(|(d, _)| d.recip());
    let sum = weights.iter().sum::<f32>();
    DeformSample {
        offsets: best.map(|(_, i)| i),
        weights: if best[0].0 < 1e-6 {
            [1., 0., 0.]
        } else {
            weights.map(|w| w / sum)
        },
    }
}
