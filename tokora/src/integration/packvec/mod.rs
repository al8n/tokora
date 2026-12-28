//! `packvec` 0.2 and 0.3 trait implementations, generated from one shared macro set so both
//! versions stay in lockstep.

#[macro_use]
mod container;
#[cfg(feature = "rowan_0_17")]
#[macro_use]
mod cst_text;
#[macro_use]
mod equivalent;
#[macro_use]
mod slice;
#[macro_use]
mod source;
#[macro_use]
mod to_equivalent;

#[cfg(test)]
#[allow(warnings)]
#[macro_use]
mod tests;

macro_rules! impl_packvec {
  ($packvec:ident) => {
    impl_packvec_container!($packvec);
    #[cfg(feature = "rowan_0_17")]
    impl_packvec_cst_text!($packvec);
    impl_packvec_equivalent!($packvec);
    impl_packvec_slice!($packvec);
    impl_packvec_source!($packvec);
    impl_packvec_to_equivalent!($packvec);

    #[cfg(test)]
    #[allow(warnings)]
    mod tests {
      packvec_tests!($packvec);
    }
  };
}

#[cfg(feature = "packvec_0_2")]
#[cfg_attr(docsrs, doc(cfg(feature = "packvec_0_2")))]
mod v0_2 {
  impl_packvec!(packvec_0_2);
}

#[cfg(feature = "packvec_0_3")]
#[cfg_attr(docsrs, doc(cfg(feature = "packvec_0_3")))]
mod v0_3 {
  impl_packvec!(packvec_0_3);
}
