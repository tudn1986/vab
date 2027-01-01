use super::*;
use vab_domain::Dims;

#[derive(Default)]
pub(super) struct Shares(Vec<(Dims, i64)>);

impl Shares {
    pub(super) fn add(&mut self, line: &Dims, base: i64) {
        let dims = Dims {
            contract: line.contract,
            project: line.project,
            ..Dims::default()
        };
        match self
            .0
            .iter_mut()
            .find(|(d, _)| d.contract == dims.contract && d.project == dims.project)
        {
            Some(s) => s.1 = s.1.saturating_add(base),
            None => self.0.push((dims, base)),
        }
    }

    pub(super) fn split(&self, amount: i64, original: i64) -> Vec<(Dims, i64, i64)> {
        let total: i64 = self.0.iter().map(|s| s.1).sum();
        if self.0.len() < 2 || total <= 0 {
            let dims = self.0.first().map(|s| s.0).unwrap_or_default();
            return vec![(dims, amount, original)];
        }
        let mut out = Vec::new();
        let (mut base, mut done, mut done_orig) = (0i64, 0i64, 0i64);
        for &(dims, b) in &self.0 {
            base = base.saturating_add(b);
            let upto = scale(amount, base, total);
            let upto_orig = scale(original, base, total);
            if upto > done {
                out.push((dims, upto - done, upto_orig - done_orig));
                done = upto;
                done_orig = upto_orig;
            }
        }
        out
    }
}
