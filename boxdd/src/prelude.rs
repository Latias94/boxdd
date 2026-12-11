//! Convenience re-exports of the most commonly used `boxdd` types.

pub use crate::{
    Aabb, BodyDef, BodyEvents, BodyId, BodyMut, BodyRef, BodyType, Capsule, CastControl, CastHit,
    ChainDef, ChainId, ChainMut, ChainRef, ChainSegment, Circle, CollisionPlane, ConstraintTuning,
    ContactData, ContactEvents, ContactId, ContactTuning, Counters, DebugDraw, DebugDrawCmd,
    DebugDrawOptions, DebugDrawRecorder, DistanceJointDef, DynamicTree, Error, ExplosionDef,
    Filter, FilterJointDef, HexColor, Hull, JointBase, JointEvents, JointId, JointMut, JointRef,
    JointType, LocalManifold, Manifold, MassData, MotionLockJointDef, MotorJointDef, MoverJointDef,
    Plane, PlaneResult, PlaneSolverResult, PogoJointDef, Polygon, Position, PrismaticJointDef,
    Profile, QueryFilter, RayResult, Result, RevoluteJointDef, Rot, Segment, SensorEvents,
    ShapeDef, ShapeId, ShapeMut, ShapeProxy, ShapeRef, ShapeType, StepTask, SurfaceMaterial,
    TaskType, Transform, TreeBoxCastInput, TreeCastControl, TreeProxyId, TreeRayCastInput,
    TreeStats, Vec2, WeldJointDef, WheelJointDef, World, WorldCapacity, WorldCastOutput, WorldDef,
    WorldScalar, WorldTransform, clip_vector, solve_planes,
};
