joint_definition! {
    /// Hold two bodies together with independently tunable linear and angular stiffness.
    WeldJointDef(b2WeldJointDef, b2DefaultWeldJointDef);
    create_weld_joint => b2CreateWeldJoint;
    axis;
    {
        /// Linear stiffness in hertz. Zero gives maximum stiffness.
        linear_hertz: hertz => linearHertz,
        /// Angular stiffness in hertz. Zero gives maximum stiffness.
        angular_hertz: hertz => angularHertz,
        linear_damping_ratio: damping => linearDampingRatio,
        angular_damping_ratio: damping => angularDampingRatio,
    }
}

typed_joint! {
    Weld, WeldJointRef, WeldJointMut, as_weld;
    weld_joint, weld_joint_mut;
    get {
        linear_hertz() -> f32 = b2WeldJoint_GetLinearHertz;
        linear_damping_ratio() -> f32 = b2WeldJoint_GetLinearDampingRatio;
        angular_hertz() -> f32 = b2WeldJoint_GetAngularHertz;
        angular_damping_ratio() -> f32 = b2WeldJoint_GetAngularDampingRatio;
    }
    set {
        set_linear_hertz(hertz: hertz) = b2WeldJoint_SetLinearHertz;
        set_linear_damping_ratio(ratio: damping) = b2WeldJoint_SetLinearDampingRatio;
        set_angular_hertz(hertz: hertz) = b2WeldJoint_SetAngularHertz;
        set_angular_damping_ratio(ratio: damping) = b2WeldJoint_SetAngularDampingRatio;
    }
}
