use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

pub const OPENING_UNBALANCED: &str = "opening_unbalanced";
pub const OPENING_OBJECT_MISSING: &str = "opening_object_missing";
pub const OPENING_ABNORMAL_SIDE: &str = "opening_abnormal_side";
pub const DIMENSION_REQUIRED: &str = "dimension_required";
pub const VOUCHER_OBJECT_MISSING: &str = "voucher_object_missing";

pub const FX_ORIGINAL_MISSING: &str = "fx_original_missing";

pub struct PolicyDef {
    pub key: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub default_mode: &'static str,
    pub value_label: Option<&'static str>,
    pub default_value: &'static str,
}

pub const CATALOG: [PolicyDef; 6] = [
    PolicyDef {
        key: OPENING_UNBALANCED,
        label: "Số dư đầu kỳ không cân (tổng Nợ ≠ tổng Có)",
        description: "Số dư đầu kỳ lệch vẫn lưu được: phần chênh lệch tự đưa vào tài khoản chờ xử lý bên dưới để sổ vẫn cân. Chưa khóa được sổ năm cho tới khi số dư đầu kỳ cân. Quy tắc này không có mức chặn, chỉ đổi được tài khoản ghi chênh lệch.",
        default_mode: "allow",
        value_label: Some("Tài khoản ghi chênh lệch số dư đầu kỳ"),
        default_value: "3388",
    },
    PolicyDef {
        key: OPENING_OBJECT_MISSING,
        label: "Số dư đầu kỳ của tài khoản theo dõi đối tượng nhưng thiếu đối tượng",
        description: "Chặn: tài khoản như 131, 331, 141 phải có mã đối tượng. Cho phép: ghi số dư không gắn đối tượng (tổng đúng, chưa có chi tiết); sổ chi tiết công nợ sẽ không có dòng theo từng đối tượng cho phần này.",
        default_mode: "block",
        value_label: None,
        default_value: "",
    },
    PolicyDef {
        key: OPENING_ABNORMAL_SIDE,
        label: "Số dư đầu kỳ nằm ngược bên với tính chất tài khoản",
        description: "Ví dụ dư Có của tài khoản tiền mặt hoặc hàng tồn kho. Chặn: từ chối. Cho phép: ghi được kèm cảnh báo. Tài khoản lưỡng tính và tài khoản điều chỉnh giảm không bị kiểm tra.",
        default_mode: "block",
        value_label: None,
        default_value: "",
    },
    PolicyDef {
        key: DIMENSION_REQUIRED,
        label: "Chứng từ thiếu chiều phân tích mà tài khoản bắt buộc",
        description: "Tài khoản có thể khai chiều bắt buộc (phòng ban, khoản mục chi phí, công trình, hợp đồng). Chặn: dòng chứng từ thiếu chiều đó bị từ chối. Cho phép: ghi được, không kiểm tra.",
        default_mode: "block",
        value_label: None,
        default_value: "",
    },
    PolicyDef {
        key: VOUCHER_OBJECT_MISSING,
        label: "Chứng từ của tài khoản theo dõi đối tượng nhưng thiếu đối tượng, hoặc đối tượng không đúng vai trò",
        description: "Áp dụng khi LƯU chứng từ (nháp), ví dụ TK 131/331/141/334 chưa chọn đối tượng, hoặc đối tượng đã chọn không có đúng vai trò (khách hàng, nhà cung cấp, nhân viên, đơn vị nội bộ — ADR 0019). Chặn: không lưu được, phải chọn đúng đối tượng trước. Cho phép: vẫn lưu được chứng từ nháp kèm cảnh báo để bổ sung sau. Dù ở chế độ nào, GHI SỔ luôn luôn vẫn bị chặn cho tới khi dòng có đủ đối tượng đúng vai trò — chính sách này không bao giờ nới lỏng việc ghi sổ.",
        default_mode: "block",
        value_label: None,
        default_value: "",
    },
    PolicyDef {
        key: FX_ORIGINAL_MISSING,
        label: "Trừ công nợ ngoại tệ bằng chứng từ chỉ có đồng",
        description: "Công nợ, khoản vay đang còn bằng ngoại tệ mà chứng từ chỉ ghi số đồng. Chặn thì phải chọn loại tiền và nhập nguyên tệ; cho phép thì vẫn ghi, kèm cảnh báo.",
        default_mode: "block",
        value_label: None,
        default_value: "",
    },
];

pub fn can_block(key: &str) -> bool {
    key != OPENING_UNBALANCED
}

pub fn def(key: &str) -> Option<&'static PolicyDef> {
    CATALOG.iter().find(|d| d.key == key)
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct PolicyView {
    pub key: String,
    pub label: String,
    pub description: String,
    pub mode: String,
    pub default_mode: String,
    pub value: String,
    pub value_label: Option<String>,
    pub updated_by: String,
    pub updated_at: String,
}

#[derive(Clone, Debug, Deserialize, ToSchema)]
pub struct PolicyInput {
    pub mode: String,
    #[serde(default)]
    pub value: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
}
