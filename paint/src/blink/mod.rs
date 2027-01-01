//! Chromium 156.0.8078.159 geometry used by the local paint pipeline.
//! Original paths, copyright notices and license terms are in upstream/.
mod layout_unit;
pub use layout_unit::LayoutUnit;
pub(crate) mod replaced;
pub(crate) mod rounded;

#[cfg(test)]
mod differential;
