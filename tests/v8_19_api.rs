#![cfg(feature = "v8_19")]

use vips::*;

fn rgb() -> Result<VipsImage<'static>> {
    VipsImage::from_memory(
        vec![255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255],
        2,
        2,
        3,
        VipsBandFormat::VIPS_FORMAT_UCHAR,
    )
}

#[test]
fn qoi_buffer_and_file_round_trip() -> Result<()> {
    init(None)?;
    let source = rgb()?;
    let encoded = source.write_qoi_buffer()?;
    assert_eq!(&encoded[..4], b"qoif");
    assert_eq!(
        VipsImage::qoiload_buffer(&encoded)?.write_to_memory()?,
        source.write_to_memory()?
    );
    assert!(VipsImage::qoiload_buffer(b"invalid qoi").is_err());
    let file = std::env::temp_dir().join(format!("vips-qoi-{}.qoi", std::process::id()));
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
    let _cleanup = Cleanup(file.clone());
    source.write_qoi(&file)?;
    assert_eq!(
        VipsImage::qoiload_file(&file)?.write_to_memory()?,
        source.write_to_memory()?
    );
    Ok(())
}

#[test]
fn qoi_buffer_thumbnails_evaluate_pixels() -> Result<()> {
    init(None)?;
    let encoded = rgb()?.write_qoi_buffer()?;
    let thumbnail = VipsImage::thumbnail_buffer(&encoded, 1, 1, VipsSize::VIPS_SIZE_BOTH)?;
    assert_eq!(thumbnail.size(), (1, 1));
    assert_eq!(thumbnail.write_to_memory()?.len(), 3);

    // At full height a one-pixel-wide crop can select the right column exactly.
    let cropped = VipsImage::thumbnail_buffer_at(&encoded, 1, 2, 1, 1)?;
    assert_eq!(cropped.size(), (1, 2));
    assert_eq!(cropped.write_to_memory()?, [0, 255, 0, 255, 255, 255]);
    Ok(())
}

#[test]
fn raw_output_depth_and_half_size_are_applied() -> Result<()> {
    init(None)?;
    // SAFETY: both strings are static and this only queries operation registration.
    let available = unsafe {
        vips_sys::vips_type_find(c"VipsOperation".as_ptr(), c"dcrawload_buffer".as_ptr()) != 0
    };
    if !available {
        eprintln!("libraw unavailable: skipping positive RAW decoding");
        return Ok(());
    }
    // The fixture contains a synthetic 64x64 Bayer ramp with no camera metadata.
    let bytes = include_bytes!("fixtures/synthetic-bayer.dng");
    let full = VipsImage::dcrawload_buffer_with_options(bytes, RawLoadOptions::default())?;
    assert_eq!(full.format(), VipsBandFormat::VIPS_FORMAT_USHORT);
    assert_eq!(full.size(), (64, 64));
    assert_eq!(full.write_to_memory_owned()?.len(), 64 * 64 * 3 * 2);

    let options = RawLoadOptions {
        half_size: true,
        auto_brightness: false,
    };
    let half = VipsImage::dcrawload_buffer_with_bit_depth(bytes, options, RawBitDepth::Eight)?;
    assert_eq!(half.format(), VipsBandFormat::VIPS_FORMAT_UCHAR);
    assert_eq!(half.size(), (32, 32));
    let pixels = half.write_to_memory_owned()?;
    assert_eq!(pixels.len(), 32 * 32 * 3);

    let half_file = VipsImage::dcrawload_file_with_bit_depth(
        "tests/fixtures/synthetic-bayer.dng",
        options,
        RawBitDepth::Eight,
    )?;
    assert_eq!(
        half_file.write_to_memory_owned()?.as_slice(),
        pixels.as_slice()
    );
    Ok(())
}

#[test]
fn cicp_colour_and_luminance() -> Result<()> {
    init(None)?;
    let source = rgb()?.colourspace(VipsInterpretation::VIPS_INTERPRETATION_scRGB)?;
    let primaries = VipsCICPColourPrimaries::VIPS_CICP_COLOUR_PRIMARIES_BT709;
    let transfer = VipsCICPTransferCharacteristics::VIPS_CICP_TRANSFER_SRGB;
    let encoded = source.scrgb2cicp(primaries, transfer, 16)?;
    let restored = encoded.cicp2scrgb()?;
    assert!(restored.subtract(&source)?.abs()?.max_value()? < 0.001);
    assert!(source.scrgb2cicp(primaries, transfer, 12).is_err());
    let threshold = source.percent_lum(100.0, 2.0)?;
    assert!((threshold - 1.0).abs() < 0.01);
    assert!(source.percent_lum(f64::NAN, 2.0).is_err());
    assert!(source.percent_lum(50.0, 0.0).is_err());
    assert!(source.percent_lum(101.0, 2.0).is_err());
    assert!(source.percent_lum(50.0, f64::INFINITY).is_err());
    Ok(())
}

#[test]
fn metadata_blob_is_borrowed_and_loop_is_normalized() -> Result<()> {
    init(None)?;
    let image = rgb()?;
    assert_eq!(image.loop_count(), 0);
    // SAFETY: metadata is changed on a private image before any borrow is made.
    unsafe {
        vips_sys::vips_image_set_int(image.as_ptr(), c"loop".as_ptr(), 3);
        vips_sys::vips_image_set_blob_copy(
            image.as_ptr(),
            c"test-blob".as_ptr(),
            b"hello".as_ptr().cast(),
            5,
        );
    }
    assert_eq!(image.loop_count(), 3);
    let blob = image.blob_value("test-blob")?;
    assert_eq!(blob, b"hello");
    assert_eq!(blob.as_ptr(), image.blob_value("test-blob")?.as_ptr());
    assert!(image.blob_value("missing-blob").is_err());
    assert!(image.blob_value("loop").is_err());
    assert!(image.blob_value("bad\0name").is_err());
    Ok(())
}

#[test]
fn specific_crop_and_thumbnail_evaluate_pixels() -> Result<()> {
    init(None)?;
    let source = rgb()?;
    assert_eq!(
        source.smartcrop_at(1, 1, 1, 1)?.write_to_memory()?,
        [255, 255, 255]
    );
    let encoded = source.write_to_buffer_owned(".png")?;
    let thumbnail = VipsImage::thumbnail_buffer_at(&encoded, 1, 2, 1, 1)?;
    assert_eq!(thumbnail.size(), (1, 2));
    assert_eq!(thumbnail.write_to_memory()?.len(), 6);
    let thumbnail = VipsImage::thumbnail_file_at("examples/images/kodim01.png", 32, 32, 100, 100)?;
    assert_eq!(thumbnail.size(), (32, 32));
    assert_eq!(thumbnail.write_to_memory()?.len(), 32 * 32 * 3);
    Ok(())
}

#[test]
fn uchar_alpha_preserves_format_and_bounds_rounding() -> Result<()> {
    init(None)?;
    let pixels = [255, 128, 64, 255, 200, 100, 50, 128, 40, 60, 80, 0];
    let image =
        VipsImage::from_memory_reference(&pixels, 3, 1, 4, VipsBandFormat::VIPS_FORMAT_UCHAR)?;
    let premultiplied = image.premultiply_uchar()?;
    assert_eq!(premultiplied.format(), VipsBandFormat::VIPS_FORMAT_UCHAR);
    assert_eq!(
        premultiplied.write_to_memory()?,
        [255, 128, 64, 255, 100, 50, 25, 128, 0, 0, 0, 0]
    );
    let restored = premultiplied.unpremultiply_uchar()?.write_to_memory()?;
    assert_eq!(&restored[..4], &pixels[..4]);
    for (actual, expected) in restored[4..8].iter().zip(&pixels[4..8]) {
        assert!(actual.abs_diff(*expected) <= 1);
    }
    assert_eq!(&restored[8..], &[0, 0, 0, 0]);
    let float = image.cast(VipsBandFormat::VIPS_FORMAT_FLOAT)?;
    assert!(float.premultiply_uchar().is_err());
    assert!(float.unpremultiply_uchar().is_err());
    assert_eq!(pixels[4], 200);
    Ok(())
}

#[test]
fn cicp_overrides_existing_transfer_metadata() -> Result<()> {
    init(None)?;
    let image = VipsImage::from_memory(
        vec![128, 64, 32],
        1,
        1,
        3,
        VipsBandFormat::VIPS_FORMAT_UCHAR,
    )?;
    assert!(image.cicp2scrgb().is_err());
    let expected = image.colourspace(VipsInterpretation::VIPS_INTERPRETATION_scRGB)?;
    // SAFETY: set metadata on this thread's private image before deriving pipelines.
    unsafe {
        vips_sys::vips_image_set_int(image.as_ptr(), c"cicp-colour-primaries".as_ptr(), 1);
        vips_sys::vips_image_set_int(image.as_ptr(), c"cicp-transfer-characteristics".as_ptr(), 8);
        vips_sys::vips_image_set_int(image.as_ptr(), c"cicp-matrix-coefficients".as_ptr(), 0);
        vips_sys::vips_image_set_int(image.as_ptr(), c"cicp-full-range-flag".as_ptr(), 1);
    }
    let converted = image.cicp2scrgb_with_encoding(
        VipsCICPColourPrimaries::VIPS_CICP_COLOUR_PRIMARIES_BT709,
        VipsCICPTransferCharacteristics::VIPS_CICP_TRANSFER_SRGB,
        VipsCICPMatrixCoefficients::VIPS_CICP_MATRIX_RGB,
    )?;
    assert!(converted.subtract(&expected)?.abs()?.max_value()? < 0.001);
    assert!(
        image
            .cicp2scrgb()?
            .subtract(&converted)?
            .abs()?
            .max_value()?
            > 0.1
    );
    let options = RawLoadOptions {
        half_size: true,
        auto_brightness: true,
    };
    assert!(VipsImage::dcrawload_buffer_with_options(b"invalid raw", options).is_err());
    assert!(VipsImage::dcrawload_file_with_options("missing-camera-file.raw", options).is_err());
    // SAFETY: the previously evaluated pipelines have completed; this image is private.
    unsafe {
        vips_sys::vips_image_set_int(image.as_ptr(), c"cicp-colour-primaries".as_ptr(), 256);
    }
    assert!(image.cicp2scrgb().is_err());
    assert!(
        image
            .cicp2scrgb_with_encoding(
                VipsCICPColourPrimaries::VIPS_CICP_COLOUR_PRIMARIES_LAST,
                VipsCICPTransferCharacteristics::VIPS_CICP_TRANSFER_SRGB,
                VipsCICPMatrixCoefficients::VIPS_CICP_MATRIX_RGB,
            )
            .is_err()
    );
    Ok(())
}
