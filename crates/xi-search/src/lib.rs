pub mod args;
pub mod info;
pub mod info_view;

mod backend;
mod branches;
mod channel;
mod github;
mod issues;
mod offline;
mod online;
mod prs;
mod query;
mod render;
mod search;
// `pub` for the sake of `info_view`'s own signature: the view function
// takes a `PackageSearchResult`, so a caller outside this crate cannot
// name the argument otherwise - and `tests/bdd_info_view.rs` has to
// build one to assert which of its fields reach a reader. The type is a
// `serde` shape over what search.nixos.org returns, so exposing it
// exposes no decision.
pub mod types;
