#[cfg(not(feature = "nested"))]
pub use {
    vde_input::{Device, nodes},
    vde_kms as kms, vde_seat as seat,
};
#[cfg(feature = "nested")]
pub use {
    vde_nested::input::{Device, nodes},
    vde_nested::{kms, seat},
};
