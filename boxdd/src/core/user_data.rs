//! Owned, `Send`-safe typed user-data store per [`crate::World`].

use core::any::Any;
use std::collections::HashMap;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum UserDataKind {
    World,
    Body,
    Shape,
    Joint,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
struct Key {
    kind: UserDataKind,
    index1: i32,
    generation: u16,
}

/// Stores Rust-owned `Send + 'static` user data for a world and its bodies, shapes, and joints.
#[derive(Default)]
pub(crate) struct UserDataStore {
    entries: HashMap<Key, Box<dyn Any + Send>>,
}

impl UserDataStore {
    #[inline]
    pub(crate) fn set<T: Send + 'static>(
        &mut self,
        kind: UserDataKind,
        index1: i32,
        generation: u16,
        value: T,
    ) {
        self.entries.insert(
            Key {
                kind,
                index1,
                generation,
            },
            Box::new(value),
        );
    }

    #[inline]
    pub(crate) fn get<T: 'static>(
        &self,
        kind: UserDataKind,
        index1: i32,
        generation: u16,
    ) -> Option<&T> {
        self.entries
            .get(&Key {
                kind,
                index1,
                generation,
            })
            .and_then(|v| v.downcast_ref::<T>())
    }

    #[inline]
    pub(crate) fn get_mut<T: 'static>(
        &mut self,
        kind: UserDataKind,
        index1: i32,
        generation: u16,
    ) -> Option<&mut T> {
        self.entries
            .get_mut(&Key {
                kind,
                index1,
                generation,
            })
            .and_then(|v| v.downcast_mut::<T>())
    }

    #[inline]
    pub(crate) fn remove(&mut self, kind: UserDataKind, index1: i32, generation: u16) {
        self.entries.remove(&Key {
            kind,
            index1,
            generation,
        });
    }

    #[inline]
    pub(crate) fn take<T: 'static>(
        &mut self,
        kind: UserDataKind,
        index1: i32,
        generation: u16,
    ) -> Option<T> {
        let key = Key {
            kind,
            index1,
            generation,
        };
        if self.entries.get(&key)?.is::<T>() {
            self.entries
                .remove(&key)
                .and_then(|v| v.downcast::<T>().ok())
                .map(|b| *b)
        } else {
            None
        }
    }
}
