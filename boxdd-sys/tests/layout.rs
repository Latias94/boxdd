use std::mem::{align_of, size_of};

use boxdd_sys::{IS_DOUBLE_PRECISION, ffi};

#[test]
fn math_and_id_layout_matches_c_headers() {
    assert_eq!(size_of::<ffi::b2Vec2>(), 8);
    assert_eq!(align_of::<ffi::b2Vec2>(), 4);
    assert_eq!(size_of::<ffi::b2Rot>(), 8);
    assert_eq!(align_of::<ffi::b2Rot>(), 4);
    assert_eq!(size_of::<ffi::b2Transform>(), 16);
    assert_eq!(align_of::<ffi::b2Transform>(), 4);
    assert_eq!(size_of::<ffi::b2AABB>(), 16);
    assert_eq!(align_of::<ffi::b2AABB>(), 4);

    if IS_DOUBLE_PRECISION {
        assert_eq!(size_of::<ffi::b2Pos>(), 16);
        assert_eq!(align_of::<ffi::b2Pos>(), 8);
        assert_eq!(size_of::<ffi::b2WorldTransform>(), 24);
        assert_eq!(align_of::<ffi::b2WorldTransform>(), 8);
    } else {
        assert_eq!(size_of::<ffi::b2Pos>(), 8);
        assert_eq!(align_of::<ffi::b2Pos>(), 4);
        assert_eq!(size_of::<ffi::b2WorldTransform>(), 16);
        assert_eq!(align_of::<ffi::b2WorldTransform>(), 4);
    }

    assert_eq!(size_of::<ffi::b2WorldId>(), 4);
    assert_eq!(align_of::<ffi::b2WorldId>(), 2);
    assert_eq!(size_of::<ffi::b2BodyId>(), 8);
    assert_eq!(size_of::<ffi::b2ShapeId>(), 8);
    assert_eq!(size_of::<ffi::b2ChainId>(), 8);
    assert_eq!(size_of::<ffi::b2JointId>(), 8);
    assert_eq!(size_of::<ffi::b2ContactId>(), 12);
}

#[test]
fn default_definitions_and_world_lifecycle() {
    unsafe {
        assert_eq!(ffi::b2IsDoublePrecision(), IS_DOUBLE_PRECISION);

        let version = ffi::b2GetVersion();
        assert_eq!(version.major, 3);
        assert!(version.minor >= 2);

        let mut def = ffi::b2DefaultWorldDef();
        assert_ne!(def.internalValue, 0);
        assert!(def.enableSleep);
        def.gravity = ffi::b2Vec2 { x: 0.0, y: -10.0 };

        let world = ffi::b2CreateWorld(&def);
        assert!(ffi::b2World_IsValid(world));

        let mut body_def = ffi::b2DefaultBodyDef();
        assert_ne!(body_def.internalValue, 0);
        body_def.type_ = ffi::b2BodyType_b2_dynamicBody;
        let body = ffi::b2CreateBody(world, &body_def);
        assert!(ffi::b2Body_IsValid(body));

        let shape_def = ffi::b2DefaultShapeDef();
        assert_ne!(shape_def.internalValue, 0);
        let box_poly = ffi::b2MakeBox(0.5, 0.5);
        let shape = ffi::b2CreatePolygonShape(body, &shape_def, &box_poly);
        assert!(ffi::b2Shape_IsValid(shape));

        ffi::b2World_Step(world, 1.0 / 60.0, 4);
        let pos = ffi::b2Body_GetPosition(body);
        assert!(pos.y < 0.0);

        ffi::b2DestroyWorld(world);
        assert!(!ffi::b2World_IsValid(world));
    }
}
