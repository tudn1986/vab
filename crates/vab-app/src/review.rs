use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewDef {
    pub code: String,
    pub group: String,
    pub title: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct ReviewItem {
    pub code: String,
    pub group: String,
    pub title: String,
    pub text: String,
    pub version: String,
    pub status: String,
    pub signed_by: String,
    pub signed_at: String,
    pub note: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct ReviewSignInput {
    pub version: String,
    #[serde(default)]
    pub note: String,
}

pub fn status_line(
    draft: &str,
    status: &str,
    signed_by: &str,
    signed_at: &str,
    note: &str,
) -> String {
    match status {
        "signed" => {
            let day = signed_at.get(..10).unwrap_or(signed_at);
            let d = if day.len() == 10 {
                format!("{}/{}/{}", &day[8..10], &day[5..7], &day[..4])
            } else {
                day.to_owned()
            };
            let n = if note.trim().is_empty() {
                String::new()
            } else {
                format!(" Ghi chú: {}", note.trim())
            };
            format!("Đã được {signed_by} rà soát và ký ngày {d}.{n}")
        }
        "changed" => format!("Nội dung đã đổi sau lần ký trước, cần rà soát và ký lại. {draft}"),
        _ => draft.to_owned(),
    }
}
