/// Adds an observer whose entity has the name of the system.
macro_rules! add_named_observer {
    ($system:expr, $app:expr) => {
        $app.world_mut().spawn((
            bevy::ecs::name::Name::new(stringify!($system)),
            bevy::ecs::observer::Observer::new($system),
        ))
    };
}
pub(crate) use add_named_observer;
