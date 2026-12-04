//! HTML/CSS source mapping: element spans, stable element ids and byte-range patches.
//!
//! The scanner follows the WHATWG tokenizer closely enough to find the exact
//! byte ranges of every element in a hand-written or model-written HTML file,
//! and builds a tree with the common implied end tags (`p`, `li`, `td`, ...).
//! It never rewrites the document: edits are expressed as [`Patch`]es that
//! replace one byte range and leave every other byte untouched.

mod anchor;
pub mod css;
mod entities;
mod ops;
mod patch;
mod scan;
mod tree;

pub use anchor::{Anchor, anchor_of, element_text, find_anchor, parent_chain, signature};
pub use entities::{decode_entities, escape_text};
pub use ops::{
    check_declaration, delete_element, duplicate_element, element_at, escape_attr, move_element,
    parse_declarations, set_attr, set_inline_style, structural,
};
pub use patch::{Patch, PatchError, apply_patch, set_text, text_editable};
pub use tree::{Attr, Closure, Document, Element, ElementId};

/// Short content hash used to detect stale edits (first 16 hex chars of BLAKE3).
pub fn doc_hash(src: &str) -> String {
    let hash = blake3::hash(src.as_bytes()).to_hex();
    hash[..16].to_string()
}
