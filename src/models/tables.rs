//! Macros that write a group of settings as a table, so that a setting and its
//! first value stand on one line.

/// Structs of settings: `name: Type = first value`. A setting that is absent
/// from a saved file gets its first value. The settings after `=>` are
/// empty at first and are saved only when they are not.
macro_rules! settings {
    ($(
        $(#[$about:meta])*
        $group:ident {
            $($(#[$note:meta])* $name:ident: $kind:ty = $first:expr,)*
            $(=> $($($optional:ident)+: $optional_kind:ty;)*)?
        }
    )+) => {$(
        $(#[$about])*
        #[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
        #[serde(default)]
        pub struct $group {
            // First, as the start of a damaged file is what can be read of it:
            // these are what the user has put in.
            $($($(
                #[serde(skip_serializing_if = "crate::models::tables::Emptiable::is_absent")]
                pub $optional: $optional_kind,
            )+)*)?
            $($(#[$note])* pub $name: $kind,)*
        }

        impl Default for $group {
            fn default() -> Self {
                Self {
                    $($name: $first,)*
                    $($($($optional: Default::default(),)+)*)?
                }
            }
        }
    )+};
}

/// Enums of which one is chosen: `Name = "what MAME calls it", "what the
/// window calls it"`.
macro_rules! choices {
    ($(
        $(#[$about:meta])*
        $choice:ident {
            $($(#[$note:meta])* $name:ident = $argument:literal, $label:literal;)+
        }
    )+) => {$(
        $(#[$about])*
        #[derive(
            Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize,
        )]
        pub enum $choice {
            $($(#[$note])* $name,)+
        }

        #[allow(dead_code)]
        impl $choice {
            pub const ALL: &'static [Self] = &[$(Self::$name),+];

            pub fn as_arg(self) -> &'static str {
                match self {
                    $(Self::$name => $argument,)+
                }
            }

            pub fn label(self) -> &'static str {
                match self {
                    $(Self::$name => crate::tr!($label),)+
                }
            }
        }
    )+};
}

pub(crate) use {choices, settings};

/// Something that need not be saved while it holds nothing.
pub trait Emptiable {
    fn is_absent(&self) -> bool;
}

impl<T> Emptiable for Option<T> {
    fn is_absent(&self) -> bool {
        self.is_none()
    }
}

impl<T> Emptiable for Vec<T> {
    fn is_absent(&self) -> bool {
        self.is_empty()
    }
}

impl<K, V> Emptiable for std::collections::HashMap<K, V> {
    fn is_absent(&self) -> bool {
        self.is_empty()
    }
}

impl<T> Emptiable for std::collections::HashSet<T> {
    fn is_absent(&self) -> bool {
        self.is_empty()
    }
}
