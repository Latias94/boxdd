joint_definition! {
    /// Control collision between two bodies without constraining their motion.
    FilterJointDef(b2FilterJointDef, b2DefaultFilterJointDef);
    create_filter_joint => b2CreateFilterJoint;
    anchor;
    {}
}

typed_joint! {
    Filter, FilterJointRef, FilterJointMut, as_filter;
    filter_joint, filter_joint_mut;
    get {}
    set {}
}
