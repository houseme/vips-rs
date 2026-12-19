//! Opt-in wrappers for libvips 8.19.
use super::*;

/// Camera RAW decoder controls available in libvips 8.19.
/// Defaults match libvips, with both options disabled.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RawLoadOptions {
    /// Decode at half size to reduce decoder work and output memory.
    pub half_size: bool,
    /// Apply histogram-based automatic brightness adjustment.
    pub auto_brightness: bool,
}

/// Output sample depth for camera RAW decoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum RawBitDepth {
    /// 8-bit unsigned samples for applications that need byte-sized output.
    Eight = 8,
    /// 16-bit unsigned samples, the default in libvips 8.19.0.
    Sixteen = 16,
}

impl<'a> VipsImage<'a> {
    /// Load camera RAW with native output depth (16-bit on libvips 8.19.0).
    /// Requires native libraw.
    pub fn dcrawload_file_with_options(
        path: impl AsRef<Path>,
        options: RawLoadOptions,
    ) -> Result<VipsImage<'static>> {
        Self::dcrawload_file_impl(path.as_ref(), options, None)
    }

    /// Load camera RAW with a fixed output depth. Requires native libraw.
    pub fn dcrawload_file_with_bit_depth(
        path: impl AsRef<Path>,
        options: RawLoadOptions,
        depth: RawBitDepth,
    ) -> Result<VipsImage<'static>> {
        Self::dcrawload_file_impl(path.as_ref(), options, Some(depth))
    }

    fn dcrawload_file_impl(
        path: &Path,
        options: RawLoadOptions,
        depth: Option<RawBitDepth>,
    ) -> Result<VipsImage<'static>> {
        let path = path_to_cstring(path)?;
        let mut out = null_mut();
        // SAFETY: valid path/output and C int values. When depth is None,
        // the null option name ends the list before the unused bitdepth value.
        let rc = unsafe {
            vips_sys::vips_dcrawload(
                path.as_ptr(),
                &mut out,
                c"half_size".as_ptr(),
                options.half_size as c_int,
                c"auto_brightness".as_ptr(),
                options.auto_brightness as c_int,
                depth.map_or(null(), |_| c"bitdepth".as_ptr()),
                depth.unwrap_or(RawBitDepth::Sixteen) as c_int,
                null() as *const c_char,
            )
        };
        result_with_ret(out, rc)
    }

    /// Decode borrowed camera RAW bytes with native output depth.
    pub fn dcrawload_buffer_with_options(
        buf: &'a [u8],
        options: RawLoadOptions,
    ) -> Result<VipsImage<'a>> {
        Self::dcrawload_buffer_impl(buf, options, None)
    }

    /// Decode borrowed camera RAW bytes with a fixed output depth.
    pub fn dcrawload_buffer_with_bit_depth(
        buf: &'a [u8],
        options: RawLoadOptions,
        depth: RawBitDepth,
    ) -> Result<VipsImage<'a>> {
        Self::dcrawload_buffer_impl(buf, options, Some(depth))
    }

    fn dcrawload_buffer_impl(
        buf: &'a [u8],
        options: RawLoadOptions,
        depth: Option<RawBitDepth>,
    ) -> Result<VipsImage<'a>> {
        let mut out = null_mut();
        // SAFETY: the output retains buf's lifetime. A null option name ends
        // the list before the unused bitdepth value when depth is None.
        let rc = unsafe {
            vips_sys::vips_dcrawload_buffer(
                buf.as_ptr().cast_mut().cast(),
                buf.len(),
                &mut out,
                c"half_size".as_ptr(),
                options.half_size as c_int,
                c"auto_brightness".as_ptr(),
                options.auto_brightness as c_int,
                depth.map_or(null(), |_| c"bitdepth".as_ptr()),
                depth.unwrap_or(RawBitDepth::Sixteen) as c_int,
                null() as *const c_char,
            )
        };
        result_with_ret(out, rc)
    }

    /// Premultiply alpha using native 8-bit output and the RGBA fast path.
    /// Requires unsigned 8-bit pixels. Alpha is the final band, with maximum 255.
    /// Integer rounding can differ from floating-point premultiplication.
    pub fn premultiply_uchar(&self) -> Result<VipsImage<'a>> {
        if self.format() != VipsBandFormat::VIPS_FORMAT_UCHAR {
            return Err(Error::Other(
                "8-bit premultiply requires UCHAR pixels".into(),
            ));
        }
        let mut out = null_mut();
        // SAFETY: live UCHAR image and correctly typed NULL-terminated varargs.
        let rc = unsafe {
            vips_sys::vips_premultiply(
                self.as_ptr(),
                &mut out,
                c"uchar".as_ptr(),
                1 as c_int,
                c"max_alpha".as_ptr(),
                255.0_f64,
                null() as *const c_char,
            )
        };
        result_with_ret(out, rc)
    }

    /// Undo alpha premultiplication with unsigned 8-bit output.
    /// Alpha is the final band, with maximum 255. Integer output is lossy.
    pub fn unpremultiply_uchar(&self) -> Result<VipsImage<'a>> {
        if self.format() != VipsBandFormat::VIPS_FORMAT_UCHAR {
            return Err(Error::Other(
                "8-bit unpremultiply requires UCHAR pixels".into(),
            ));
        }
        let mut out = null_mut();
        // SAFETY: live UCHAR image, final-band alpha, terminated typed varargs.
        let rc = unsafe {
            vips_sys::vips_unpremultiply(
                self.as_ptr(),
                &mut out,
                c"uchar".as_ptr(),
                1 as c_int,
                c"max_alpha".as_ptr(),
                255.0_f64,
                null() as *const c_char,
            )
        };
        result_with_ret(out, rc)
    }

    /// Convert pixels to scRGB with explicit CICP encoding overrides.
    /// Uses full-range RGB encoding. The matrix must be the RGB identity matrix.
    /// A fresh lazy header applies metadata overrides without copying pixels.
    /// PQ and HLG use BT.2408 reference white, with 1.0 corresponding to 203 nits.
    pub fn cicp2scrgb_with_encoding(
        &self,
        primaries: vips_sys::VipsCICPColourPrimaries,
        transfer: vips_sys::VipsCICPTransferCharacteristics,
        matrix: vips_sys::VipsCICPMatrixCoefficients,
    ) -> Result<VipsImage<'a>> {
        if primaries == vips_sys::VipsCICPColourPrimaries::VIPS_CICP_COLOUR_PRIMARIES_LAST
            || transfer == vips_sys::VipsCICPTransferCharacteristics::VIPS_CICP_TRANSFER_LAST
            || matrix != vips_sys::VipsCICPMatrixCoefficients::VIPS_CICP_MATRIX_RGB
        {
            return Err(Error::Other(
                "CICP conversion requires valid encoding enums and the RGB identity matrix".into(),
            ));
        }
        // A fresh lazy image header avoids mutating the input or a cached copy.
        let tagged = Self::new()?;
        // SAFETY: both images are live; the fresh destination receives a lazy pipeline.
        ffi::ret_to_result(unsafe { vips_sys::vips_image_write(self.as_ptr(), tagged.as_ptr()) })?;
        // SAFETY: this fresh header is private. Setting metadata copies scalar values.
        // Native 8.19.0 builds its LUT from metadata even when overrides are set.
        unsafe {
            vips_sys::vips_image_set_int(
                tagged.as_ptr(),
                c"cicp-colour-primaries".as_ptr(),
                primaries as c_int,
            );
            vips_sys::vips_image_set_int(
                tagged.as_ptr(),
                c"cicp-transfer-characteristics".as_ptr(),
                transfer as c_int,
            );
            vips_sys::vips_image_set_int(
                tagged.as_ptr(),
                c"cicp-matrix-coefficients".as_ptr(),
                matrix as c_int,
            );
            vips_sys::vips_image_set_int(tagged.as_ptr(), c"cicp-full-range-flag".as_ptr(), 1);
        }
        tagged.cicp2scrgb()
    }

    /// Load a Quite OK Image (QOI) file. Requires native QOI support.
    pub fn qoiload_file(path: impl AsRef<Path>) -> Result<VipsImage<'static>> {
        let path = path_to_cstring(path.as_ref())?;
        let mut out = null_mut();
        // SAFETY: valid path and output pointer; varargs end in NULL.
        let rc =
            unsafe { vips_sys::vips_qoiload(path.as_ptr(), &mut out, null() as *const c_char) };
        result_with_ret(out, rc)
    }

    /// Decode QOI bytes, retaining the input lifetime throughout lazy evaluation.
    pub fn qoiload_buffer(buf: &'a [u8]) -> Result<VipsImage<'a>> {
        let mut out = null_mut();
        // SAFETY: libvips reads the buffer; the returned image retains its lifetime.
        let rc = unsafe {
            vips_sys::vips_qoiload_buffer(
                buf.as_ptr().cast_mut().cast(),
                buf.len(),
                &mut out,
                null() as *const c_char,
            )
        };
        result_with_ret(out, rc)
    }

    /// Save a QOI file using the native encoder.
    pub fn write_qoi(&self, path: impl AsRef<Path>) -> Result<()> {
        let path = path_to_cstring(path.as_ref())?;
        // SAFETY: live image, valid path and NULL-terminated varargs.
        ffi::ret_to_result(unsafe {
            vips_sys::vips_qoisave(self.as_ptr(), path.as_ptr(), null() as *const c_char)
        })
    }

    /// Encode QOI into native-owned storage, avoiding an additional Rust copy.
    pub fn write_qoi_buffer(&self) -> Result<crate::VipsOwnedBuffer> {
        let mut ptr = null_mut();
        let mut len = 0;
        // SAFETY: valid image and outputs; returned storage is released by g_free.
        let rc = unsafe {
            vips_sys::vips_qoisave_buffer(
                self.as_ptr(),
                &mut ptr,
                &mut len,
                null() as *const c_char,
            )
        };
        // SAFETY: adopt the output before propagating a native error.
        let buffer = unsafe { crate::VipsOwnedBuffer::from_raw(ptr, len) }?;
        ffi::ret_to_result(rc)?;
        Ok(buffer)
    }

    /// Convert CICP-tagged pixels to linear scRGB using their colour metadata.
    pub fn cicp2scrgb(&self) -> Result<VipsImage<'a>> {
        // Native 8.19.0 requires complete metadata to populate its conversion tables.
        let mut values = [0; 4];
        for (name, value) in [
            c"cicp-colour-primaries",
            c"cicp-transfer-characteristics",
            c"cicp-matrix-coefficients",
            c"cicp-full-range-flag",
        ]
        .iter()
        .zip(&mut values)
        {
            // SAFETY: live image, static field name and writable scalar output.
            ffi::ret_to_result(unsafe {
                vips_sys::vips_image_get_int(self.as_ptr(), name.as_ptr(), value)
            })?;
        }
        if !(0..=255).contains(&values[0])
            || !(0..=255).contains(&values[1])
            || values[2] != 0
            || values[3] != 1
        {
            return Err(Error::Other(
                "CICP conversion requires valid full-range RGB metadata".into(),
            ));
        }
        let mut out = null_mut();
        // SAFETY: live input, valid output, terminated varargs.
        let rc =
            unsafe { vips_sys::vips_CICP2scRGB(self.as_ptr(), &mut out, null() as *const c_char) };
        result_with_ret(out, rc)
    }

    /// Encode scRGB as full-range RGB CICP with the requested primaries and transfer.
    /// `depth` must be 8 or 16. Conversion may clip out-of-gamut values.
    pub fn scrgb2cicp(
        &self,
        primaries: vips_sys::VipsCICPColourPrimaries,
        transfer: vips_sys::VipsCICPTransferCharacteristics,
        depth: i32,
    ) -> Result<VipsImage<'a>> {
        if !matches!(depth, 8 | 16) {
            return Err(Error::Other("CICP depth must be 8 or 16".into()));
        }
        let mut out = null_mut();
        // SAFETY: enum arguments use C int promotion; depth has been validated.
        let rc = unsafe {
            vips_sys::vips_scRGB2CICP(
                self.as_ptr(),
                &mut out,
                c"colour_primaries".as_ptr(),
                primaries as c_int,
                c"transfer_characteristics".as_ptr(),
                transfer as c_int,
                c"depth".as_ptr(),
                depth,
                null() as *const c_char,
            )
        };
        result_with_ret(out, rc)
    }

    /// BT.709 luminance percentile for a linear RGB float image (at least 3 bands).
    /// The histogram spans `0..=max`, in input units. For libvips 8.19 PQ/HLG
    /// conversions, 1.0 corresponds to BT.2408 reference white (203 nits).
    pub fn percent_lum(&self, percent: f64, max: f64) -> Result<f64> {
        if !(0.0..=100.0).contains(&percent) || !(1e-9..=1e9).contains(&max) {
            return Err(Error::Other(
                "invalid luminance percentile or histogram maximum".into(),
            ));
        }
        let mut threshold = 0.0;
        // SAFETY: live image and double output, finite validated scalar arguments.
        let rc = unsafe {
            vips_sys::vips_percent_lum(
                self.as_ptr(),
                percent,
                &mut threshold,
                c"max".as_ptr(),
                max,
                null() as *const c_char,
            )
        };
        ffi::ret_to_result(rc)?;
        Ok(threshold)
    }

    /// Animation loop count, with libvips' legacy GIF handling and fallback to zero.
    pub fn loop_count(&self) -> i32 {
        // SAFETY: accessor borrows a live image.
        unsafe { vips_sys::vips_image_get_loop(self.as_ptr()) }
    }

    /// Borrow blob metadata without copying it. The bytes remain tied to this image.
    /// Missing fields and fields with a different metadata type return an error.
    pub fn blob_value(&self, name: &str) -> Result<&[u8]> {
        let name =
            CString::new(name).map_err(|_| Error::Other("metadata name contains NUL".into()))?;
        let mut blob = null_mut();
        // SAFETY: getter returns a borrowed blob owned by the image.
        ffi::ret_to_result(unsafe {
            vips_sys::vips_image_get_blob_value(self.as_ptr(), name.as_ptr(), &mut blob)
        })?;
        if blob.is_null() {
            return Err(Error::Other("libvips returned a null metadata blob".into()));
        }
        let mut len = 0;
        // SAFETY: live borrowed blob and valid length output.
        let data = unsafe { vips_sys::vips_blob_get(blob, &mut len) }.cast::<u8>();
        if len > isize::MAX as usize || (len > 0 && data.is_null()) {
            return Err(Error::Other(
                "invalid metadata blob length or pointer".into(),
            ));
        }
        if len == 0 {
            return Ok(&[]);
        }
        // SAFETY: immutable blob storage remains alive for the borrow of self.
        Ok(unsafe { std::slice::from_raw_parts(data, len) })
    }

    /// Crop around a specified input-pixel point of interest.
    pub fn smartcrop_at(&self, width: i32, height: i32, x: i32, y: i32) -> Result<VipsImage<'a>> {
        let mut out = null_mut();
        // SAFETY: native code validates dimensions and coordinates; varargs match C types.
        let rc = unsafe {
            vips_sys::vips_smartcrop(
                self.as_ptr(),
                &mut out,
                width,
                height,
                c"interesting".as_ptr(),
                VipsInteresting::VIPS_INTERESTING_SPECIFIC as c_int,
                c"interesting_x".as_ptr(),
                x,
                c"interesting_y".as_ptr(),
                y,
                null() as *const c_char,
            )
        };
        result_with_ret(out, rc)
    }

    /// Load and crop a thumbnail around an input-pixel point, using shrink-on-load.
    pub fn thumbnail_file_at(
        path: impl AsRef<Path>,
        width: i32,
        height: i32,
        x: i32,
        y: i32,
    ) -> Result<VipsImage<'static>> {
        let path = path_to_cstring(path.as_ref())?;
        let mut out = null_mut();
        // SAFETY: valid path/output; native loader validates dimensions and coordinates.
        let rc = unsafe {
            vips_sys::vips_thumbnail(
                path.as_ptr(),
                &mut out,
                width,
                c"height".as_ptr(),
                height,
                c"crop".as_ptr(),
                VipsInteresting::VIPS_INTERESTING_SPECIFIC as c_int,
                c"interesting_x".as_ptr(),
                x,
                c"interesting_y".as_ptr(),
                y,
                null() as *const c_char,
            )
        };
        result_with_ret(out, rc)
    }

    /// Decode and crop a thumbnail around an input-pixel point.
    /// Uses shrink-on-load when supported by the decoder. QOI decodes in full.
    pub fn thumbnail_buffer_at(
        buf: &'a [u8],
        width: i32,
        height: i32,
        x: i32,
        y: i32,
    ) -> Result<VipsImage<'a>> {
        let mut out = null_mut();
        if buf.starts_with(b"qoif") {
            // QOI decodes the whole image. Its source loader cannot reopen the
            // thumbnail pipeline in 8.19.0, so use the decoded-image entry point.
            let image = Self::qoiload_buffer(buf)?;
            // SAFETY: live image and output; varargs match the native thumbnail options.
            let rc = unsafe {
                vips_sys::vips_thumbnail_image(
                    image.as_ptr(),
                    &mut out,
                    width,
                    c"height".as_ptr(),
                    height,
                    c"crop".as_ptr(),
                    VipsInteresting::VIPS_INTERESTING_SPECIFIC as c_int,
                    c"interesting_x".as_ptr(),
                    x,
                    c"interesting_y".as_ptr(),
                    y,
                    null() as *const c_char,
                )
            };
            return result_with_ret(out, rc);
        }
        // SAFETY: the result retains buf's lifetime; varargs match C types.
        let rc = unsafe {
            vips_sys::vips_thumbnail_buffer(
                buf.as_ptr().cast_mut().cast(),
                buf.len(),
                &mut out,
                width,
                c"height".as_ptr(),
                height,
                c"crop".as_ptr(),
                VipsInteresting::VIPS_INTERESTING_SPECIFIC as c_int,
                c"interesting_x".as_ptr(),
                x,
                c"interesting_y".as_ptr(),
                y,
                null() as *const c_char,
            )
        };
        result_with_ret(out, rc)
    }
}
