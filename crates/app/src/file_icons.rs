//! File type icons on screen: the pictures of [`crate::file_art`], drawn once for each look and
//! size and kept.
//!
//! They are drawn at exactly the pixels they take on the display (GPUI's own SVG images are drawn
//! bigger and shrunk), so the small form's edges stay on whole pixels at 100%. Drawing one takes
//! a fraction of a millisecond and a screen of files needs only a few, so it is done when first
//! shown, as GPUI does for every other icon.

use std::collections::HashMap;
use std::sync::Arc;

use arke_core::file_look::Look;
use arke_ui::file_art_shell::{self, PlaceArt};
use gpui::{AnyElement, App, Global, Pixels, RenderImage, Window, img, prelude::*};

use crate::theme;

/// Drawn icons kept; past it (sizing the icons view with the slider makes many) they are drawn
/// again as needed.
const KEPT: usize = 256;

/// Which picture is drawn: a file kind's look, or a place's shell icon.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Source {
    Look(Look),
    Place(PlaceArt),
}

/// A source and the side in physical pixels it was drawn at.
type Key = (Source, i32);

#[derive(Default)]
struct Drawn(HashMap<Key, Arc<RenderImage>>);

impl Global for Drawn {}

/// The icon of `look`, `side` wide.
pub(crate) fn icon(look: Look, side: Pixels) -> AnyElement {
    source_icon(Source::Look(look), side)
}

/// The Windows shell icon of a place (a known folder, This PC, the network, the bin), `side` wide.
pub(crate) fn place_icon(art: PlaceArt, side: Pixels) -> AnyElement {
    source_icon(Source::Place(art), side)
}

fn source_icon(src: Source, side: Pixels) -> AnyElement {
    img(move |window: &mut Window, cx: &mut App| {
        // Picked by the physical pixels it is drawn at, so a 300% display gets the 48 px art
        // instead of a 16 px one stretched three times.
        let px = (f32::from(side) * window.scale_factor()).round().max(1.) as i32;
        drawn((src, px), window, cx).map(Ok)
    })
    .size(side)
    .flex_none()
    .into_any_element()
}

fn drawn(key: Key, window: &mut Window, cx: &mut App) -> Option<Arc<RenderImage>> {
    if let Some(image) = cx.default_global::<Drawn>().0.get(&key) {
        return Some(Arc::clone(image));
    }
    let (src, px) = key;
    // Win11 skin: the Windows shell icon (PNG) instead of the built-in SVG art.
    let png = match src {
        Source::Look(look) => file_art_shell::shell_png(look.art, px),
        Source::Place(art) => file_art_shell::place_png(art, px),
    };
    let image = shell_image(png)?;
    let kept = &mut cx.default_global::<Drawn>().0;
    let old = if kept.len() >= KEPT {
        std::mem::take(kept)
    } else {
        HashMap::new()
    };
    kept.insert(key, Arc::clone(&image));
    for (_, image) in old {
        // Also out of GPU memory; what is on screen is drawn again.
        cx.drop_image(image, Some(window));
    }
    Some(image)
}

/// Decodes a PNG file-type icon (from the Windows shell) into a GPUI image.
fn shell_image(png: &[u8]) -> Option<Arc<RenderImage>> {
    let rgba = image::load_from_memory(png).ok()?.to_rgba8();
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(rgba)])))
}
