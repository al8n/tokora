#[cfg(feature = "std")]
mod allocators;
// `CstText` exists only with `rowan`, which turns on `std`.
#[cfg(feature = "rowan_0_17")]
mod cst_text;
#[cfg(any(feature = "std", feature = "alloc"))]
mod slice;
#[cfg(any(feature = "std", feature = "alloc"))]
mod source;

// The conversions exist for `SharedSize` budgets, which packvec has only with `std` or `alloc`.
#[cfg(any(feature = "std", feature = "alloc"))]
mod to_equivalent;
