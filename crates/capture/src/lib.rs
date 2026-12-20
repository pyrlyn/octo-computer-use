//! One scoped frame on demand. No file IO, screen enumeration or input API.
#![forbid(unsafe_code)]
use octo_core::session::{Decision, Policy, Status, Target};

#[derive(Clone, PartialEq, Eq)]
pub struct Scope {
    pub target: Target,
    pub generation: u64,
    pub width: u32,
    pub height: u32,
    pub scale: u8,
}

pub struct Pixels {
    pub scope: Scope,
    pub grayscale: Vec<u8>,
}

pub enum Evidence {
    Accessibility(String),
    Pixels(Pixels),
    LocalOcr(String),
}

/// Recheck the host's active grant and OS permission on each access. A
/// provider must only acquire the specified window, never a desktop crop.
pub trait Window {
    fn authorization(&self, scope: &Scope) -> Result<(), Status>;
    fn accessibility(&self, scope: &Scope) -> Result<Option<String>, Status>;
    fn capture_authorized(&self, scope: &Scope) -> Result<(), Status>;
    fn frame(&self, scope: &Scope) -> Result<Pixels, Status>;
}

pub struct Observation<'a> {
    pub scope: &'a Scope,
    pub policy: &'a Policy,
    pub capture: Decision,
    pub ocr: bool,
}

impl Observation<'_> {
    pub fn read(&self, window: &impl Window) -> Result<Evidence, Status> {
        self.policy.permitted(false)?;
        window.authorization(self.scope)?;
        if let Some(text) = window.accessibility(self.scope)? {
            window.authorization(self.scope)?;
            return Ok(Evidence::Accessibility(text));
        }
        match self.capture {
            Decision::Ask => return Err(Status::ApprovalRequired),
            Decision::Deny => return Err(Status::Denied),
            Decision::Allow => {}
        }
        let s = self.scope;
        if !matches!(s.scale, 1 | 2) || s.width == 0 || s.height == 0 {
            return Err(Status::InvalidRequest);
        }
        let count = u64::from(s.width) * u64::from(s.height);
        if count > 16 * 1024 * 1024 {
            return Err(Status::LimitReached);
        }
        window.authorization(s)?;
        window.capture_authorized(s)?;
        let pixels = window.frame(s)?;
        window.authorization(s)?;
        window.capture_authorized(s)?;
        if pixels.scope.target != s.target {
            return Err(Status::TargetChanged);
        }
        if pixels.scope != *s || pixels.grayscale.len() != count as usize {
            return Err(Status::StaleSnapshot);
        }
        if self.ocr
            && let Some(text) = digits(&pixels)
        {
            return Ok(Evidence::LocalOcr(text));
        }
        Ok(Evidence::Pixels(pixels))
    }
}

impl Pixels {
    /// Recognize only the specified counter inside an already authorized
    /// window. The origin is in window points measured from the top left.
    pub fn counter(&self, origin: [u32; 2], count: u8) -> Option<Evidence> {
        let s = &self.scope;
        let scale = u32::from(s.scale);
        if !matches!(scale, 1 | 2)
            || !(1..=16).contains(&count)
            || u64::from(s.width) * u64::from(s.height) != self.grayscale.len() as u64
        {
            return None;
        }
        let [width, height] = [4 * u32::from(count) * scale, 5 * scale];
        let x = origin[0].checked_mul(scale)?;
        let y = origin[1].checked_mul(scale)?;
        if x.checked_add(width)? > s.width || y.checked_add(height)? > s.height {
            return None;
        }
        let mut grayscale = Vec::with_capacity((width * height) as usize);
        for row in y..y + height {
            let start = row as usize * s.width as usize + x as usize;
            grayscale.extend_from_slice(&self.grayscale[start..start + width as usize]);
        }
        digits(&Pixels {
            scope: Scope {
                width,
                height,
                ..s.clone()
            },
            grayscale,
        })
        .map(Evidence::LocalOcr)
    }
}

// Exact 3x5 digit cells for the synthetic counter only. Reject uncertain
// pixels, partial cells, non-blank gutters and non-matching shapes.
fn digits(p: &Pixels) -> Option<String> {
    const GLYPHS: [u16; 10] = [
        0o75557, 0o26227, 0o71747, 0o71717, 0o55711, 0o74717, 0o74757, 0o71111, 0o75757, 0o75717,
    ];
    let scale = usize::from(p.scope.scale);
    let w = p.scope.width as usize;
    if p.scope.height as usize != 5 * scale || !w.is_multiple_of(4 * scale) || w > 4 * scale * 16 {
        return None;
    }
    let mut result = String::new();
    for start in (0..w).step_by(4 * scale) {
        let mut bits = 0u16;
        for y in 0..5 {
            for x in 0..4 {
                let base = y * scale * w + start + x * scale;
                let pixel = p.grayscale[base];
                if !matches!(pixel, 0 | 255) || (x == 3 && pixel == 0) {
                    return None;
                }
                for dy in 0..scale {
                    let i = base + dy * w;
                    if !p.grayscale[i..i + scale].iter().all(|v| *v == pixel) {
                        return None;
                    }
                }
                if x < 3 {
                    bits = (bits << 1) | u16::from(pixel == 0);
                }
            }
        }
        let index = GLYPHS.iter().position(|v| *v == bits)?;
        result.push(char::from(b'0' + index as u8));
    }
    Some(result)
}
