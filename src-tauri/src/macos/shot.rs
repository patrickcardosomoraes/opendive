//! The picture of the screen: only taken when it is needed, and already small.

use crate::models::Rect;
use core_foundation::base::{CFType, CFTypeRef, TCFType};
use core_foundation::boolean::CFBoolean;
use core_foundation::data::{CFData, CFDataRef, CFMutableDataRef};
use core_foundation::dictionary::{CFDictionary, CFDictionaryRef};
use core_foundation::number::CFNumber;
use core_foundation::string::{CFString, CFStringRef};
use std::ffi::c_void;
use std::path::Path;

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGContextDrawImage(context: *mut c_void, rect: core_graphics::geometry::CGRect, image: CFTypeRef);
    fn CGBitmapContextCreateImage(context: *mut c_void) -> CFTypeRef;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFDataCreateMutable(allocator: CFTypeRef, capacity: isize) -> CFMutableDataRef;
}

#[link(name = "ImageIO", kind = "framework")]
extern "C" {
    static kCGImageSourceCreateThumbnailFromImageAlways: CFStringRef;
    static kCGImageSourceThumbnailMaxPixelSize: CFStringRef;
    static kCGImageDestinationLossyCompressionQuality: CFStringRef;
    fn CGImageSourceCreateWithData(data: CFDataRef, options: CFDictionaryRef) -> CFTypeRef;
    fn CGImageSourceCreateImageAtIndex(source: CFTypeRef, index: usize, options: CFDictionaryRef) -> CFTypeRef;
    fn CGImageSourceCreateThumbnailAtIndex(source: CFTypeRef, index: usize, options: CFDictionaryRef) -> CFTypeRef;
    fn CGImageDestinationCreateWithData(data: CFMutableDataRef, kind: CFStringRef, count: usize, options: CFDictionaryRef) -> CFTypeRef;
    fn CGImageDestinationAddImage(destination: CFTypeRef, image: CFTypeRef, properties: CFDictionaryRef);
    fn CGImageDestinationFinalize(destination: CFTypeRef) -> bool;
}

fn own(value: CFTypeRef) -> Option<CFType> {
    (!value.is_null()).then(|| unsafe { CFType::wrap_under_create_rule(value) })
}

/// Shrinks the capture to `max_side` pixels. A Retina capture is four times larger than what the
/// models look at, and all of it would have to be uploaded.
pub fn shrink(file: &Path, max_side: u32) -> Option<Vec<u8>> {
    let bytes = CFData::from_buffer(&std::fs::read(file).ok()?);
    unsafe {
        let source = own(CGImageSourceCreateWithData(bytes.as_concrete_TypeRef(), std::ptr::null()))?;
        let options = CFDictionary::from_CFType_pairs(&[
            (
                CFString::wrap_under_get_rule(kCGImageSourceCreateThumbnailFromImageAlways).as_CFType(),
                CFBoolean::true_value().as_CFType(),
            ),
            (
                CFString::wrap_under_get_rule(kCGImageSourceThumbnailMaxPixelSize).as_CFType(),
                CFNumber::from(max_side as i32).as_CFType(),
            ),
        ]);
        let image = own(CGImageSourceCreateThumbnailAtIndex(
            source.as_CFTypeRef(),
            0,
            options.as_concrete_TypeRef(),
        ))?;
        encode(image.as_CFTypeRef())
    }
}

/// As a small picture for the AI.
unsafe fn encode(image: CFTypeRef) -> Option<Vec<u8>> {
    let out = own(CFDataCreateMutable(std::ptr::null(), 0) as CFTypeRef)?;
    let destination = own(CGImageDestinationCreateWithData(
        out.as_CFTypeRef() as CFMutableDataRef,
        CFString::from_static_string("public.jpeg").as_concrete_TypeRef(),
        1,
        std::ptr::null(),
    ))?;
    let quality = CFDictionary::from_CFType_pairs(&[(
        CFString::wrap_under_get_rule(kCGImageDestinationLossyCompressionQuality).as_CFType(),
        CFNumber::from(0.6f64).as_CFType(),
    )]);
    CGImageDestinationAddImage(
        destination.as_CFTypeRef(),
        image,
        quality.as_concrete_TypeRef(),
    );
    if !CGImageDestinationFinalize(destination.as_CFTypeRef()) {
        return None;
    }
    Some(CFData::wrap_under_get_rule(out.as_CFTypeRef() as CFDataRef).bytes().to_vec())
}

/// Each picture of a window in its place on an empty screen, back to front.
pub fn lay_out(windows: &[(Vec<u8>, Rect)], screen: (f64, f64), max_side: u32) -> Option<Vec<u8>> {
    use core_graphics::base::kCGImageAlphaNoneSkipLast;
    use core_graphics::color_space::CGColorSpace;
    use core_graphics::context::CGContext;
    use core_graphics::geometry::{CGPoint, CGRect, CGSize};
    use foreign_types::ForeignType;
    if windows.is_empty() {
        return None;
    }
    let scale = f64::from(max_side) / screen.0.max(screen.1);
    let (width, height) = ((screen.0 * scale).round(), (screen.1 * scale).round());
    let space = CGColorSpace::create_device_rgb();
    let canvas = CGContext::create_bitmap_context(None, width as usize, height as usize, 8, 0, &space, kCGImageAlphaNoneSkipLast);
    canvas.set_rgb_fill_color(0.5, 0.5, 0.5, 1.0);
    canvas.fill_rect(CGRect::new(&CGPoint::new(0.0, 0.0), &CGSize::new(width, height)));
    for (bytes, place) in windows {
        let bytes = CFData::from_buffer(bytes);
        unsafe {
            let source = own(CGImageSourceCreateWithData(bytes.as_concrete_TypeRef(), std::ptr::null()))?;
            let image = own(CGImageSourceCreateImageAtIndex(source.as_CFTypeRef(), 0, std::ptr::null()))?;
            // Here the vertical axis starts at the bottom.
            let at = CGPoint::new(place.x * scale, height - (place.y + place.height) * scale);
            let rect = CGRect::new(&at, &CGSize::new(place.width * scale, place.height * scale));
            CGContextDrawImage(canvas.as_ptr() as *mut c_void, rect, image.as_CFTypeRef());
        }
    }
    unsafe {
        let picture = own(CGBitmapContextCreateImage(canvas.as_ptr() as *mut c_void))?;
        encode(picture.as_CFTypeRef())
    }
}
