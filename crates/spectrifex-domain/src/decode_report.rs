//! What decoding a file without painting it measured.

use crate::media::{DecodePath, MediaTime};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodeReport {
    /// The name of the decoder.
    pub decoder: String,
    pub path: DecodePath,
    pub frames: u32,
    /// How long it took.
    pub elapsed: MediaTime,
    /// The processor time of the whole program meanwhile, all cores added.
    pub cpu: MediaTime,
}

impl DecodeReport {
    pub fn fps(&self) -> f64 {
        per_second(f64::from(self.frames), self.elapsed)
    }

    /// Processor use as a percentage of one core: two busy cores are 200.
    pub fn cpu_percent(&self) -> f64 {
        per_second(self.cpu.as_secs_f64(), self.elapsed) * 100.0
    }

    pub fn to_text(&self) -> String {
        let path = match &self.path {
            DecodePath::Hardware => "hardware".to_string(),
            DecodePath::Software { reason } => format!("software ({reason})"),
        };
        format!(
            "{} · {path} · {} fotogramas en {:.2} s · {:.0} fps · CPU {:.0} % de un núcleo",
            self.decoder,
            self.frames,
            self.elapsed.as_secs_f64(),
            self.fps(),
            self.cpu_percent()
        )
    }
}

fn per_second(amount: f64, time: MediaTime) -> f64 {
    let seconds = time.as_secs_f64();
    if seconds > 0.0 {
        amount / seconds
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_says_how_fast_and_how_busy() {
        let report = DecodeReport {
            decoder: "h264".into(),
            path: DecodePath::Hardware,
            frames: 900,
            elapsed: MediaTime::from_secs_f64(1.5),
            cpu: MediaTime::from_secs_f64(0.3),
        };
        assert_eq!(
            report.to_text(),
            "h264 · hardware · 900 fotogramas en 1.50 s · 600 fps · CPU 20 % de un núcleo"
        );
    }

    #[test]
    fn a_report_of_no_time_divides_by_nothing() {
        let report = DecodeReport {
            decoder: "x".into(),
            path: DecodePath::Software {
                reason: "pedido por software".into(),
            },
            frames: 0,
            elapsed: MediaTime::ZERO,
            cpu: MediaTime::ZERO,
        };
        assert_eq!((report.fps(), report.cpu_percent()), (0.0, 0.0));
        assert!(report.to_text().contains("software (pedido por software)"));
    }
}
