//! Run with `cargo run --release --features v8_19 --example alpha_bench`.
//! Compares materialized float-plus-cast and native 8-bit alpha pipelines with ABBA samples.
use std::hint::black_box;
use std::time::{Duration, Instant};
use vips::*;

fn sample(image: &VipsImage<'_>, fast: bool) -> Result<Duration> {
    let start = Instant::now();
    let output = if fast {
        image.premultiply_uchar()?
    } else {
        image
            .premultiply(None)?
            .cast(VipsBandFormat::VIPS_FORMAT_UCHAR)?
    }
    .write_to_memory_owned()?;
    black_box(output.as_slice());
    Ok(start.elapsed())
}

fn median(samples: &mut [Duration]) -> Duration {
    samples.sort_unstable();
    samples[samples.len() / 2]
}

fn main() -> Result<()> {
    init(Some("alpha-bench"))?;
    let image = VipsImage::from_memory(
        vec![127; 2048 * 2048 * 4],
        2048,
        2048,
        4,
        VipsBandFormat::VIPS_FORMAT_UCHAR,
    )?;
    vips::set_max_operations(0);
    let reference = image
        .premultiply(None)?
        .cast(VipsBandFormat::VIPS_FORMAT_UCHAR)?;
    let error = image
        .premultiply_uchar()?
        .subtract(&reference)?
        .abs()?
        .max_value()?;
    assert!(error <= 1.0, "8-bit rounding difference exceeded one level");
    for _ in 0..3 {
        sample(&image, false)?;
        sample(&image, true)?;
    }
    let mut float_cast = Vec::new();
    let mut uchar = Vec::new();
    let mut first_baseline = Vec::new();
    let mut last_baseline = Vec::new();
    for _ in 0..10 {
        for (phase, mode) in [false, true, true, false].into_iter().enumerate() {
            let elapsed = sample(&image, mode)?;
            if mode {
                uchar.push(elapsed);
            } else {
                float_cast.push(elapsed);
            }
            if phase == 0 {
                first_baseline.push(elapsed);
            }
            if phase == 3 {
                last_baseline.push(elapsed);
            }
        }
    }
    let float_cast = median(&mut float_cast);
    let uchar = median(&mut uchar);
    let first = median(&mut first_baseline).as_secs_f64();
    let last = median(&mut last_baseline).as_secs_f64();
    let drift = (last / first - 1.0).abs();
    println!(
        "libvips={} pixels=2048x2048x4 bytes={} samples_per_mode=20 float_cast_median={float_cast:?} uchar_median={uchar:?} baseline_drift={drift:.3}",
        version_string(),
        2048 * 2048 * 4
    );
    if drift <= 0.10 {
        println!(
            "ratio={:.3} baseline_drift_gate=pass",
            uchar.as_secs_f64() / float_cast.as_secs_f64()
        );
    } else {
        println!("baseline_drift_gate=failed: inconclusive; rerun under a stable workload");
    }
    Ok(())
}
