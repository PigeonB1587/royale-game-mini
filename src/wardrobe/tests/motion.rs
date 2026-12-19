use super::*;

// Compare displacements rather than silhouettes: the fitted setup coordinates
// differ, but each influence should get exactly the original slot's animation.
fn sample(c: &SkeletonController, slot: &str) -> (usize, Vec<f32>) {
    let s = c.skeleton.find_slot(slot).unwrap();
    unsafe {
        let a = s.attachment().unwrap().c_ptr();
        assert_eq!((*a).type_0, SP_ATTACHMENT_MESH);
        let v = &*a.cast::<spVertexAttachment>();
        let s = &*s.c_ptr();
        let mut offsets = vec![];
        if s.deformCount > 0 {
            let n = s.deformCount as usize;
            offsets = std::slice::from_raw_parts(s.deform, n).to_vec();
            if v.bones.is_null() {
                assert_eq!(v.verticesCount, s.deformCount);
                for (i, x) in offsets.iter_mut().enumerate() {
                    *x -= *v.vertices.add(i);
                }
            } else {
                assert_eq!(v.verticesCount * 2, s.deformCount * 3);
            }
        }
        (v.timelineAttachment as usize, offsets)
    }
}

fn fixture() -> Wardrobe {
    let atlas = Arc::new(Atlas::new_from_file(crate::assets::CHARACTER_ATLAS).unwrap());
    let data = Arc::new(
        SkeletonBinary::new(atlas.clone())
            .read_skeleton_data_file(crate::assets::CHARACTER_SKELETON)
            .unwrap(),
    );
    Wardrobe::load(data, atlas, "Fox/-Fox").unwrap()
}

#[test]
fn tiger_tail_replaces_only_the_native_tail_atlas_region() {
    const TAIL: &str = "costumes_tail";
    const REGION: &str = "dlc/mobile-legacy/costumes/full/tiger_player_tail";
    let mut w = fixture();
    let data = w.data.clone();
    let mut c = SkeletonController::new(
        data.clone(),
        Arc::new(AnimationStateData::new(data.clone())),
    );
    w.apply(&mut c).unwrap();
    let attachment = |c: &SkeletonController, slot| {
        c.skeleton
            .find_slot(slot)
            .unwrap()
            .attachment()
            .map(|a| a.c_ptr())
    };
    let pants = attachment(&c, "costumes_pants");
    let slot = data.find_slot(TAIL).unwrap();
    let skin = data.find_skin("default").unwrap();
    let dlc = w
        .dlc_atlases
        .iter()
        .find_map(|atlas| atlas.find_region(REGION).map(|r| r.c_ptr()))
        .unwrap();
    unsafe {
        let template =
            spSkin_getAttachment(skin.c_ptr(), slot.index() as i32, c"tail_chicken".as_ptr());
        assert!(!template.is_null());
        assert_eq!((*template).type_0, SP_ATTACHMENT_REGION);
        let template = &*template.cast::<spRegionAttachment>();
        let original = template.region;
        w.selected[1] = w.items[1]
            .iter()
            .position(|i| i.inventory_id == "ClothesTigerPlayer")
            .unwrap();
        w.apply(&mut c).unwrap();
        assert_eq!(attachment(&c, "costumes_pants"), pants);
        let active = attachment(&c, TAIL).unwrap();
        assert_eq!((*active).type_0, SP_ATTACHMENT_REGION);
        let active = &*active.cast::<spRegionAttachment>();
        assert!(!std::ptr::eq(active, template));
        assert_eq!(active.region, dlc.cast());
        assert_eq!(active.rendererObject, dlc.cast());
        assert_ne!(active.region, original);
        assert_eq!(template.region, original);
        let transform =
            |a: &spRegionAttachment| [a.x, a.y, a.rotation, a.scaleX, a.scaleY, a.width, a.height];
        assert_eq!(transform(active), transform(template));
        assert_eq!(
            c.skeleton.find_slot(TAIL).unwrap().bone().data().name(),
            "tail"
        );
        let skeleton = &*c.skeleton.c_ptr();
        let draw_order =
            std::slice::from_raw_parts(skeleton.drawOrder, skeleton.slotsCount as usize);
        let order = |name| {
            draw_order
                .iter()
                .position(|&s| s == c.skeleton.find_slot(name).unwrap().c_ptr())
                .unwrap()
        };
        assert!(order(TAIL) < order("costumes_pants"));
    }
}

#[test]
fn fitted_dlc_preserves_slot_motion_across_keyframes() {
    let wardrobe = fixture();
    let data = &wardrobe.data;
    let state = Arc::new(AnimationStateData::new(data.clone()));
    let animate = |id: &str, clip: &str, slot: &str| {
        let mut w = wardrobe.fork();
        let mut c = SkeletonController::new(data.clone(), state.clone());
        w.selected[1] = w.items[1]
            .iter()
            .position(|i| i.inventory_id == id)
            .unwrap();
        w.apply(&mut c).unwrap();
        let dt = data.find_animation(clip).unwrap().duration() / 40.;
        c.animation_state
            .set_animation_by_name(0, clip, false)
            .unwrap();
        (0..=40)
            .map(|i| {
                c.update(if i == 0 { 0. } else { dt }, Physics::Update);
                w.apply_visibility(&mut c);
                sample(&c, slot)
            })
            .collect::<Vec<_>>()
    };
    for (item, slot, clip, size) in [
        (
            "ClothesHanFu2021",
            "costumes_L_sleeve_front",
            "emotes/emote_SARturdaynight",
            24,
        ),
        (
            "ClothesPenguin",
            "costumes_L_sleeve",
            "emotes/emote_SARturdaynight",
            44,
        ),
        (
            "ClothesDressRedQueen",
            "costumes_R_sleeve_front",
            "emotes/emote_laugh",
            28,
        ),
        (
            "ClothesHanFu2021",
            "costumes_R_sleeve",
            "emotes/emote_aerobics",
            48,
        ),
        (
            "ClothesYuji",
            "costumes_dress",
            "emotes/emote_robot_dance",
            296,
        ),
        ("ClothesOneyear", "costumes_body", "crawl/crawl", 456),
        ("ClothesFisherman2021", "costumes_body", "crawl/crawl", 456),
        ("ClothesFormalRabbit", "costumes_body", "crawl/crawl", 456),
    ] {
        let native = if slot == "costumes_dress" {
            "ClothesNightDressBlack"
        } else {
            "ClothesSuitBlack"
        };
        let reference = animate(native, clip, slot);
        let fitted = animate(item, clip, slot);
        assert!(
            reference
                .iter()
                .any(|(_, v)| v.len() == size && v.iter().any(|x| x.abs() > 0.001)),
            "no deformation for {slot}: {clip}"
        );
        for ((source, a), (target, b)) in reference.iter().zip(&fitted) {
            assert_eq!(source, target, "{slot}");
            assert_eq!(a.len(), b.len(), "{slot}");
            assert!(
                a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.0001),
                "{slot}: {clip}"
            );
        }
    }
}

// Sample the actual renderer's world-space vertices. A shallow slot copy lets
// us compare the same bones and pose with just the deformation disabled.
fn world(c: &SkeletonController, name: &str, deform: bool) -> Vec<f32> {
    let slot = c.skeleton.find_slot(name).unwrap();
    // SAFETY: controller and skin stay live, slot borrows all buffers and
    // computeWorldVertices writes exactly worldVerticesLength floats.
    unsafe {
        let mut s = *slot.c_ptr();
        if !deform {
            s.deformCount = 0;
        }
        assert!(!s.attachment.is_null());
        assert_eq!((*s.attachment).type_0, SP_ATTACHMENT_MESH);
        let v = s.attachment.cast::<spVertexAttachment>();
        let n = (*v).worldVerticesLength;
        let mut out = vec![0.; n as usize];
        spVertexAttachment_computeWorldVertices(v, &mut s, 0, n, out.as_mut_ptr(), 0, 2);
        assert!(out.iter().all(|x| x.is_finite()));
        out
    }
}

fn equip(w: &mut Wardrobe, id: &str, clip: &str) -> SkeletonController {
    let data = w.data.clone();
    let mut c = SkeletonController::new(data.clone(), Arc::new(AnimationStateData::new(data)));
    w.selected[1] = w.items[1]
        .iter()
        .position(|i| i.inventory_id == id)
        .unwrap();
    w.apply(&mut c).unwrap();
    c.animation_state
        .set_animation_by_name(0, clip, false)
        .unwrap();
    c
}

#[test]
fn special_cuts_receive_deformation_in_addition_to_skeletal_motion() {
    let mut w = fixture();
    for (id, slot) in [
        ("ClothesCottonPanda", "costumes_body"),
        ("ClothesDressPeachBlossom", "costumes_body"),
        ("ClothesPortableConsole", "costumes_body"),
        ("ClothesZongzi", "costumes_body"),
        ("ClothesLittleBee", "costumes_body"),
        ("ClothesCorn", "costumes_body"),
        ("ClothesCucumber", "costumes_body"),
        ("ClothesMoonlight", "costumes_body"),
        ("ClothesLittleRed", "costumes_body_back"),
        ("ClothesDressRedQueen", "costumes_body"),
        ("ClothesSnow", "costumes_dress"),
        ("ClothesMech", "costumes_dress"),
    ] {
        let clip = if slot == "costumes_dress" {
            "emotes/emote_robot_dance"
        } else {
            "crawl/crawl"
        };
        let mut c = equip(&mut w, id, clip);
        let dt = w.data.find_animation(clip).unwrap().duration() / 40.;
        let mut peak = 0_f32;
        for frame in 0..=40 {
            c.update(if frame == 0 { 0. } else { dt }, Physics::Update);
            w.apply_visibility(&mut c);
            let actual = world(&c, slot, true);
            assert_eq!(actual, world(&c, slot, true), "redraw changed {id}");
            for (a, b) in actual.iter().zip(world(&c, slot, false)) {
                peak = peak.max((a - b).abs());
            }
        }
        assert!(peak > 0.001, "{id} {slot} has no vertex motion from {clip}");
    }
}

#[test]
fn gloves_stay_at_the_animated_wrist() {
    let mut w = fixture();
    for id in [
        "ClothesPenguin",
        "ClothesTigerBoy",
        "ClothesSkating",
        "ClothesSkiing",
        "ClothesCoatWinter",
        "ClothesMech",
        "ClothesMatchman",
    ] {
        for clip in [
            "idle/idle",
            "emotes/emote_aerobics",
            "crawl/crawl",
            "parachute/parachute",
        ] {
            let mut c = equip(&mut w, id, clip);
            let dt = w.data.find_animation(clip).unwrap().duration() / 40.;
            for frame in 0..=40 {
                c.update(if frame == 0 { 0. } else { dt }, Physics::Update);
                w.apply_visibility(&mut c);
                let quad = world(&c, "hand_extra2", true);
                assert_eq!(quad.len(), 8);
                let center = |i| (quad[i] + quad[i + 4]) * 0.5;
                let wrist = c.skeleton.find_bone("claws_hand_L").unwrap();
                let distance = (center(0) - wrist.world_x()).hypot(center(1) - wrist.world_y());
                let radius = (center(0) - quad[0]).hypot(center(1) - quad[1]);
                assert!(
                    distance < radius * 0.5,
                    "{id} {clip} {frame}: {distance} from wrist"
                );
            }
        }
    }
}
