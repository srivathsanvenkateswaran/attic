//! Port of analysis/StyleScores.kt and analysis/StyleLabels.kt: the five strongest Discogs styles,
//! their byte codec for the database, and the 400 labels bundled with the model.

#[derive(Debug, thiserror::Error)]
pub enum StyleError {
    #[error("expected {expected} scores, got {got}")]
    WrongWidth { expected: usize, got: usize },
    #[error("style label {0} out of range")]
    LabelOutOfRange(usize),
    #[error("cannot read style labels: {0}")]
    Json(#[from] serde_json::Error),
    #[error("expected {expected} style labels, got {got}")]
    WrongLabelCount { expected: usize, got: usize },
    #[error("style metadata has no classes array")]
    NoClasses,
}

/// One of a song's strongest styles: an index into [`StyleLabels`] and the model's averaged score, 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StyleScore {
    pub label: usize,
    pub score: f32,
}

/// Averages the model's style scores over a song's patches. Each patch's `activations` row holds one
/// independent sigmoid per style, so the song's score for a style is the mean of that style's column.
pub struct StyleAverager {
    size: usize,
    sum: Vec<f64>,
    patches: usize,
}

impl StyleAverager {
    pub fn new(size: usize) -> Self {
        Self {
            size,
            sum: vec![0.0; size],
            patches: 0,
        }
    }

    pub fn add(&mut self, row: &[f32]) -> Result<(), StyleError> {
        if row.len() != self.size {
            return Err(StyleError::WrongWidth {
                expected: self.size,
                got: row.len(),
            });
        }
        for (sum, value) in self.sum.iter_mut().zip(row) {
            *sum += *value as f64;
        }
        self.patches += 1;
        Ok(())
    }

    pub fn mean(&self) -> Vec<f32> {
        (0..self.size)
            .map(|i| {
                if self.patches == 0 {
                    0.0
                } else {
                    (self.sum[i] / self.patches as f64) as f32
                }
            })
            .collect()
    }

    /// The `count` highest means, highest first. Ties keep the label order. Empty before any patch.
    pub fn top(&self, count: usize) -> Vec<StyleScore> {
        if self.patches == 0 {
            Vec::new()
        } else {
            StyleCodec::top(&self.mean(), count)
        }
    }
}

/// The stored form of a song's top styles: per style, the label index and the score scaled to 0..65535,
/// both as little-endian unsigned 16-bit numbers. Five styles take 20 bytes.
pub struct StyleCodec;

impl StyleCodec {
    pub const TOP: usize = 5;
    const ENTRY_BYTES: usize = 4;
    const SCALE: f32 = 65_535.0;

    pub fn top(scores: &[f32], count: usize) -> Vec<StyleScore> {
        let mut order: Vec<usize> = (0..scores.len()).collect();
        order.sort_by(|&a, &b| {
            scores[b]
                .partial_cmp(&scores[a])
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.cmp(&b))
        });
        order
            .into_iter()
            .take(count)
            .map(|label| StyleScore {
                label,
                score: scores[label],
            })
            .collect()
    }

    pub fn encode(styles: &[StyleScore]) -> Result<Vec<u8>, StyleError> {
        let mut bytes = Vec::with_capacity(styles.len() * Self::ENTRY_BYTES);
        for style in styles {
            if style.label > 0xFFFF {
                return Err(StyleError::LabelOutOfRange(style.label));
            }
            bytes.extend((style.label as u16).to_le_bytes());
            let scaled = (style.score.clamp(0.0, 1.0) * Self::SCALE).round() as u16;
            bytes.extend(scaled.to_le_bytes());
        }
        Ok(bytes)
    }

    /// A blob of the wrong length decodes as far as it goes.
    pub fn decode(bytes: &[u8]) -> Vec<StyleScore> {
        bytes
            .as_chunks::<{ Self::ENTRY_BYTES }>()
            .0
            .iter()
            .map(|chunk| StyleScore {
                label: u16::from_le_bytes([chunk[0], chunk[1]]) as usize,
                score: u16::from_le_bytes([chunk[2], chunk[3]]) as f32 / Self::SCALE,
            })
            .collect()
    }
}

/// The 400 Discogs styles the model scores, in the order of its `activations` output. They come from
/// Essentia's metadata file for the model, bundled unchanged as [`StyleLabels::ASSET`].
#[derive(Debug, Clone)]
pub struct StyleLabels {
    pub labels: Vec<String>,
}

impl StyleLabels {
    pub const ASSET: &str = "discogs-effnet-bsdynamic-1.json";
    pub const SEPARATOR: &str = "---";
    pub const COUNT: usize = 400;

    pub fn new(labels: Vec<String>) -> Result<Self, StyleError> {
        if labels.len() != Self::COUNT {
            return Err(StyleError::WrongLabelCount {
                expected: Self::COUNT,
                got: labels.len(),
            });
        }
        Ok(Self { labels })
    }

    /// "Pop" for "Pop---Bollywood". A label without the separator is its own genre.
    pub fn genre(&self, index: usize) -> &str {
        self.labels[index]
            .split(Self::SEPARATOR)
            .next()
            .unwrap_or("")
    }

    /// "Bollywood" for "Pop---Bollywood".
    pub fn style(&self, index: usize) -> &str {
        self.labels[index]
            .split_once(Self::SEPARATOR)
            .map_or("", |(_, style)| style)
    }

    /// Reads Essentia's metadata JSON: the labels are its `classes` array.
    pub fn parse(json: &str) -> Result<Self, StyleError> {
        let value: serde_json::Value = serde_json::from_str(json)?;
        let classes = value
            .get("classes")
            .and_then(serde_json::Value::as_array)
            .ok_or(StyleError::NoClasses)?;
        Self::new(
            classes
                .iter()
                .map(|value| value.as_str().unwrap_or_default().to_string())
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bundled() -> StyleLabels {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../app/src/main/assets/discogs-effnet-bsdynamic-1.json"
        );
        StyleLabels::parse(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    fn assert_close(actual: &[f32], expected: &[f32], tolerance: f32) {
        assert_eq!(actual.len(), expected.len());
        for (a, e) in actual.iter().zip(expected) {
            assert!((a - e).abs() <= tolerance, "{a} differs from {e}");
        }
    }

    #[test]
    fn averages_each_style_over_patches() {
        let mut averager = StyleAverager::new(3);
        averager.add(&[0.2, 0.9, 0.0]).unwrap();
        averager.add(&[0.4, 0.1, 1.0]).unwrap();
        assert_close(&averager.mean(), &[0.3, 0.5, 0.5], 1e-6);
    }

    #[test]
    fn top_is_highest_first_with_ties_in_label_order() {
        let mut averager = StyleAverager::new(4);
        averager.add(&[0.1, 0.5, 0.5, 0.7]).unwrap();
        assert_eq!(
            vec![3, 1, 2],
            averager
                .top(3)
                .into_iter()
                .map(|style| style.label)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn top_takes_five_by_default() {
        let mut averager = StyleAverager::new(StyleLabels::COUNT);
        let scores: Vec<f32> = (0..StyleLabels::COUNT).map(|i| i as f32 / 1000.0).collect();
        averager.add(&scores).unwrap();
        assert_eq!(
            vec![399, 398, 397, 396, 395],
            averager
                .top(StyleCodec::TOP)
                .into_iter()
                .map(|style| style.label)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn no_patches_give_no_styles() {
        assert!(
            StyleAverager::new(StyleLabels::COUNT)
                .top(StyleCodec::TOP)
                .is_empty()
        );
    }

    #[test]
    fn rejects_a_row_of_the_wrong_width() {
        assert!(StyleAverager::new(3).add(&[0.0; 4]).is_err());
    }

    #[test]
    fn codec_keeps_labels_and_scores_to_four_decimals() {
        let styles = vec![
            StyleScore {
                label: 399,
                score: 0.81234,
            },
            StyleScore {
                label: 0,
                score: 0.5,
            },
            StyleScore {
                label: 271,
                score: 0.00003,
            },
            StyleScore {
                label: 12,
                score: 1.0,
            },
            StyleScore {
                label: 7,
                score: 0.0,
            },
        ];
        let bytes = StyleCodec::encode(&styles).unwrap();
        assert_eq!(20, bytes.len());
        let back = StyleCodec::decode(&bytes);
        assert_eq!(
            styles.iter().map(|style| style.label).collect::<Vec<_>>(),
            back.iter().map(|style| style.label).collect::<Vec<_>>()
        );
        for (a, b) in styles.iter().zip(&back) {
            assert!((a.score - b.score).abs() <= 1.0 / 65_535.0);
        }
    }

    #[test]
    fn codec_clamps_scores_outside_zero_to_one() {
        let back = StyleCodec::decode(
            &StyleCodec::encode(&[
                StyleScore {
                    label: 1,
                    score: 1.5,
                },
                StyleScore {
                    label: 2,
                    score: -0.2,
                },
            ])
            .unwrap(),
        );
        assert_eq!(1.0, back[0].score);
        assert_eq!(0.0, back[1].score);
    }

    #[test]
    fn empty_blob_is_no_styles() {
        assert!(StyleCodec::decode(&[]).is_empty());
        assert_eq!(1, StyleCodec::decode(&[0; 6]).len());
    }

    #[test]
    fn has_one_label_per_model_output() {
        assert_eq!(StyleLabels::COUNT, bundled().labels.len());
    }

    #[test]
    fn splits_genre_from_style() {
        let labels = bundled();
        assert_eq!("Blues---Boogie Woogie", labels.labels[0]);
        assert_eq!("Blues", labels.genre(0));
        assert_eq!("Boogie Woogie", labels.style(0));
        let bollywood = labels
            .labels
            .iter()
            .position(|label| label == "Pop---Bollywood")
            .unwrap();
        assert_eq!("Pop", labels.genre(bollywood));
        assert_eq!("Bollywood", labels.style(bollywood));
    }

    #[test]
    fn keeps_commas_and_slashes_inside_genre_names() {
        let labels = bundled();
        let genres: std::collections::HashSet<&str> =
            (0..labels.labels.len()).map(|i| labels.genre(i)).collect();
        assert!(genres.contains("Folk, World, & Country"));
        assert!(genres.contains("Funk / Soul"));
        assert_eq!(15, genres.len());
    }

    #[test]
    fn every_label_has_genre_and_style() {
        for label in &bundled().labels {
            assert!(label.contains(StyleLabels::SEPARATOR), "{label}");
        }
    }

    #[test]
    fn rejects_a_list_of_the_wrong_length() {
        assert!(StyleLabels::parse(r#"{"classes": ["Pop---Ballad"]}"#).is_err());
    }
}
