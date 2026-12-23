//! TPS files: landmarks and curves.

use crate::error::{Error, Result};
use crate::shape::Points;
use crate::text::lines;

#[derive(Debug, Clone, PartialEq)]
pub struct TpsSpecimen {
    pub id: Option<String>,
    /// Text after the count on the `LM=` line; Modan2 uses it as a name.
    pub label: Option<String>,
    pub image: Option<String>,
    pub comment: Option<String>,
    pub scale: Option<f64>,
    pub landmarks: Points,
    pub curves: Vec<Points>,
}

/// Reads every specimen. Unlike Modan2, a specimen with curves but no landmarks
/// (`LM=0`, an outline) is kept, specimens sharing an ID are all kept, and a count
/// that does not match its header is an error rather than silently wrong data.
///
/// `OUTLINES=` is read like `CURVES=`; outlines stored as chain codes are refused.
///
/// Coordinates are returned as written, including the `-999` missing marker.
pub fn parse(text: &str) -> Result<Vec<TpsSpecimen>> {
    let mut out = Vec::new();
    let mut current: Option<Draft> = None;
    let mut dim = None;
    let mut last_line = 0;
    for (number, raw) in lines(text) {
        last_line = number;
        let line = raw.trim();
        if line.is_empty() || line.starts_with(['#', '"', '\'']) {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            let Some(draft) = current.as_mut() else {
                return Err(Error::parse(number, "expected LM= before coordinates"));
            };
            draft.coordinates(line, number, &mut dim)?;
            continue;
        };
        let value = value.trim();
        let key = key.trim().to_ascii_uppercase();
        if key == "LM" || key == "LM3" {
            if let Some(done) = current.take() {
                out.push((done.finish(number)?, number));
            }
            let (count, label) = value
                .split_once(char::is_whitespace)
                .map_or((value, ""), |(c, l)| (c, l.trim()));
            let mut draft = Draft::new(parse_count(count, number)?);
            draft.label = text_value(label);
            current = Some(draft);
            continue;
        }
        let Some(draft) = current.as_mut() else {
            return Err(Error::parse(number, format!("{key}= before the first LM=")));
        };
        draft.keyword(&key, value, number)?;
    }
    if let Some(done) = current {
        out.push((done.finish(last_line)?, last_line));
    }
    let dim = dim.unwrap_or(2);
    out.into_iter()
        .map(|(raw, line)| {
            raw.build(dim)
                .map_err(|e| Error::parse(line, e.to_string()))
        })
        .collect()
}

#[derive(Default)]
struct Draft {
    id: Option<String>,
    label: Option<String>,
    image: Option<String>,
    comment: Option<String>,
    scale: Option<f64>,
    landmarks: Vec<f64>,
    landmarks_left: usize,
    curves: Vec<Vec<f64>>,
    curves_left: usize,
    points_left: usize,
}

impl Draft {
    fn new(count: usize) -> Self {
        Self {
            landmarks_left: count,
            ..Self::default()
        }
    }

    fn coordinates(&mut self, line: &str, number: usize, dim: &mut Option<usize>) -> Result<()> {
        let mut values = Vec::with_capacity(3);
        for field in line.split_whitespace() {
            match field.parse::<f64>() {
                Ok(v) if v.is_finite() => values.push(v),
                _ => return Err(Error::parse(number, format!("'{field}' is not a number"))),
            }
        }
        let expected = *dim.get_or_insert(values.len());
        if values.len() != expected || !(2..=3).contains(&expected) {
            return Err(Error::parse(
                number,
                format!(
                    "{} coordinates where 2 or 3 (the same throughout) were expected",
                    values.len()
                ),
            ));
        }
        if self.landmarks_left > 0 {
            self.landmarks_left -= 1;
            self.landmarks.extend(values);
        } else if let (Some(curve), true) = (self.curves.last_mut(), self.points_left > 0) {
            self.points_left -= 1;
            curve.extend(values);
        } else {
            return Err(Error::parse(
                number,
                "more coordinates than the header announced",
            ));
        }
        Ok(())
    }

    fn keyword(&mut self, key: &str, value: &str, number: usize) -> Result<()> {
        self.check_complete(number)?;
        match key {
            "ID" => self.id = text_value(value),
            "IMAGE" => self.image = text_value(value),
            "COMMENT" => self.comment = text_value(value),
            "SCALE" => {
                let scale = value.parse::<f64>().ok().filter(|s| s.is_finite());
                self.scale =
                    Some(scale.ok_or_else(|| Error::parse(number, "SCALE is not a number"))?);
            }
            "CURVES" | "OUTLINES" => {
                self.curves_left = self.curves_left.saturating_add(parse_count(value, number)?);
            }
            "CHC" => {
                return Err(Error::parse(number, "chain codes (CHC=) are not supported"));
            }
            "POINTS" => {
                if self.curves_left == 0 {
                    return Err(Error::parse(number, "more curves than CURVES= announced"));
                }
                self.curves_left -= 1;
                self.points_left = parse_count(value, number)?;
                self.curves.push(Vec::new());
            }
            // Programs add their own keywords; they do not affect the coordinates.
            _ => {}
        }
        Ok(())
    }

    fn check_complete(&self, number: usize) -> Result<()> {
        let missing = self.landmarks_left + self.points_left;
        if missing > 0 {
            return Err(Error::parse(
                number,
                format!("{missing} more coordinate lines were expected"),
            ));
        }
        Ok(())
    }

    fn finish(self, number: usize) -> Result<Self> {
        self.check_complete(number)?;
        if self.curves_left > 0 {
            return Err(Error::parse(number, "fewer curves than CURVES= announced"));
        }
        Ok(self)
    }

    fn build(self, dim: usize) -> Result<TpsSpecimen> {
        Ok(TpsSpecimen {
            id: self.id,
            label: self.label,
            image: self.image,
            comment: self.comment,
            scale: self.scale,
            landmarks: Points::new(dim, self.landmarks)?,
            curves: self
                .curves
                .into_iter()
                .map(|c| Points::new(dim, c))
                .collect::<Result<_>>()?,
        })
    }
}

fn parse_count(value: &str, number: usize) -> Result<usize> {
    value
        .trim()
        .parse()
        .map_err(|_| Error::parse(number, format!("'{value}' is not a count")))
}

fn text_value(value: &str) -> Option<String> {
    (!value.is_empty()).then(|| value.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_landmarks_curves_and_metadata() {
        let text = "LM=2 first\n1 2\n3 4\nCURVES=1\nPOINTS=3\n0 0\n1 0\n1 1\n\
                    IMAGE=a b.jpg\nID=7\nSCALE=0.5\n\nlm=2\n5 6\n7 8\nID=7\n";
        let s = parse(text).unwrap();
        assert_eq!(s.len(), 2, "a shared ID must not merge specimens");
        assert_eq!(s[0].label.as_deref(), Some("first"));
        assert_eq!(s[0].image.as_deref(), Some("a b.jpg"));
        assert_eq!(s[0].scale, Some(0.5));
        assert_eq!(s[0].curves[0].len(), 3);
        assert_eq!(s[1].landmarks.coords(), &[5.0, 6.0, 7.0, 8.0]);
    }

    #[test]
    fn keeps_outlines_without_landmarks() {
        let s = parse("LM=0\nCURVES=1\nPOINTS=3\n0 0\n1 0\n0 1\nID=x\n").unwrap();
        assert!(s[0].landmarks.is_empty());
        assert_eq!(s[0].curves[0].len(), 3);
    }

    #[test]
    fn reads_outlines_and_old_line_endings() {
        let text = "LM=0\nOUTLINES=1\nPOINTS=3\n0 0\n1 0\n0 1\nID=x\n";
        let expected = parse(&text.replace("OUTLINES", "CURVES")).unwrap();
        assert_eq!(parse(text).unwrap(), expected);
        assert_eq!(parse(&text.replace('\n', "\r")).unwrap(), expected);
        assert_eq!(parse(&text.replace('\n', "\r\n")).unwrap(), expected);
        let both = "LM=0\nCURVES=1\nPOINTS=1\n0 0\nOUTLINES=1\nPOINTS=1\n1 1\n";
        assert_eq!(parse(both).unwrap()[0].curves.len(), 2);
        let chain = parse("LM=0\nOUTLINES=1\nCHC=5\n312 481 1.0 1.0 0 0 1 2 3 -1\n");
        assert!(chain.unwrap_err().to_string().contains("CHC"));
    }

    #[test]
    fn wrong_counts_name_the_line() {
        for (text, line) in [
            ("LM=2\n1 2\nID=1\n", 3),
            ("LM=1\n1 2\n3 4\n", 3),
            ("1 2\n", 1),
            ("LM=2\n1 2\n1 2 3\n", 3),
            ("LM=1\n1 nan\n", 2),
        ] {
            assert!(
                matches!(parse(text), Err(Error::Parse { line: l, .. }) if l == line),
                "{text:?}"
            );
        }
    }
}
