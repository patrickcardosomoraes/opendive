//! The picture of the screen: only taken when it is needed, and already small.

use core_foundation::base::{CFType, CFTypeRef, TCFType};
use core_foundation::boolean::CFBoolean;
use core_foundation::data::{CFData, CFDataRef, CFMutableDataRef};
use core_foundation::dictionary::{CFDictionary, CFDictionaryRef};
use core_foundation::number::CFNumber;
use core_foundation::string::{CFString, CFStringRef};
use std::path::Path;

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
            image.as_CFTypeRef(),
            quality.as_concrete_TypeRef(),
        );
        if !CGImageDestinationFinalize(destination.as_CFTypeRef()) {
            return None;
        }
        Some(CFData::wrap_under_get_rule(out.as_CFTypeRef() as CFDataRef).bytes().to_vec())
    }
}
