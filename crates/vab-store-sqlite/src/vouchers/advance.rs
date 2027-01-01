use vab_app::{AppError, ErrorKind};
use vab_domain::Voucher;
use vab_domain::posting::{PostingContext, price_with_advances};

pub(super) fn check(v: &Voucher, ctx: &PostingContext) -> Result<(), AppError> {
    let auto: Vec<bool> = v
        .lines
        .iter()
        .map(|l| l.amount.foreign.as_ref().is_some_and(|f| f.advance))
        .collect();
    if !auto.contains(&true) {
        return Ok(());
    }
    let mut lines = v.lines.clone();
    price_with_advances(&mut lines, &auto, v.cash_functional, ctx)?;
    for (i, (new, old)) in lines.iter().zip(&v.lines).enumerate() {
        if new.amount.amount != old.amount.amount {
            return Err(AppError::new(
                ErrorKind::Conflict,
                "fx_advance_changed",
                format!(
                    "Dòng {}: khoản ứng trước đã đổi từ lúc cất, số đồng nay là {} thay vì {}. Mở chứng từ, cất lại rồi ghi sổ.",
                    i + 1,
                    new.amount.amount.get(),
                    old.amount.amount.get()
                ),
            ));
        }
    }
    Ok(())
}
