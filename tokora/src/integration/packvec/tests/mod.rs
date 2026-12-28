#[cfg(feature = "std")]
#[macro_use]
mod allocators;
// `CstText` exists only with `rowan`, which turns on `std`.
#[cfg(feature = "rowan_0_17")]
#[macro_use]
mod cst_text;
#[cfg(any(feature = "std", feature = "alloc"))]
#[macro_use]
mod slice;
#[cfg(any(feature = "std", feature = "alloc"))]
#[macro_use]
mod source;

// The conversions exist for `SharedSize` budgets, which packvec has only with `std` or `alloc`.
#[cfg(any(feature = "std", feature = "alloc"))]
#[macro_use]
mod to_equivalent;

macro_rules! packvec_tests {
  ($packvec:ident) => {
    #[cfg(feature = "std")]
    packvec_allocator_tests!($packvec);
    #[cfg(feature = "rowan_0_17")]
    packvec_cst_text_tests!($packvec);
    #[cfg(any(feature = "std", feature = "alloc"))]
    packvec_slice_tests!($packvec);
    #[cfg(any(feature = "std", feature = "alloc"))]
    packvec_source_tests!($packvec);
    #[cfg(any(feature = "std", feature = "alloc"))]
    packvec_to_equivalent_tests!($packvec);
  };
}
