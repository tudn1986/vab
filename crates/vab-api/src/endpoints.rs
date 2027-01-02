use crate::gate::{Endpoint, Gate::*};
use crate::{
    AppState, handlers_ai as ai, handlers_ai_skills as ais, handlers_appsettings as aps,
    handlers_assembly as asm, handlers_assets as asx, handlers_backup as bkp, handlers_bank as bk,
    handlers_bankacct as ba, handlers_books as b, handlers_branch as br, handlers_cash as ca,
    handlers_cash_forecast as dbt, handlers_cashcount as cc, handlers_cashitem as mt,
    handlers_catalog_ext as cx, handlers_cit as ci, handlers_contracts as hdg, handlers_core as c,
    handlers_costing as gtc, handlers_custody as ctd, handlers_deferred as dfr,
    handlers_dimensions as dm, handlers_dimextra as dx, handlers_drill as dr,
    handlers_export as ex, handlers_ext101h as xh, handlers_fx_issue as txq,
    handlers_fx_reval as fxr, handlers_gdt as gd, handlers_gdt_account as gda,
    handlers_gdt_ds as gds, handlers_general as th, handlers_import as im, handlers_jobcost as jc,
    handlers_listing as lst, handlers_loans as kuv, handlers_orders as od, handlers_pairs as cap,
    handlers_partners as pa, handlers_payroll as py, handlers_policy as po,
    handlers_prodcost as pc, handlers_production as lsx, handlers_recurring as rc,
    handlers_review as rv, handlers_start as sx, handlers_stock as st, handlers_stock_doc as sd,
    handlers_taxreturn as tret, handlers_taxxml as txx, handlers_trade as tr, handlers_tvan as tv,
    handlers_vat as vt,
};
use axum::Router;
use axum::routing::{delete, get, post, put};
use std::sync::Arc;
use vab_domain::permission::{Action as A, Function as F};

macro_rules! method_fn {
    (GET, $h:path) => {
        get($h)
    };
    (POST, $h:path) => {
        post($h)
    };
    (PUT, $h:path) => {
        put($h)
    };
    (DELETE, $h:path) => {
        delete($h)
    };
}

macro_rules! opt_str {
    () => {
        None
    };
    ($s:literal) => {
        Some($s)
    };
}

macro_rules! is_given {
    () => {
        false
    };
    ($s:literal) => {
        true
    };
}

macro_rules! opt_raw {
    () => {
        None
    };
    ($k:ident) => {
        Some(crate::gate::RawBody::$k)
    };
}

macro_rules! opt_resp {
    () => {
        None
    };
    (($n:literal, $list:literal)) => {
        Some(($n, $list))
    };
}

macro_rules! api {
    ($(
        $m:ident $path:literal => $h:path, $g:expr, $sum:literal
        $( req $req:literal )? $( opt_req $opt:literal )? $( body $raw:ident )? $( res $res:literal )? $( res_list $rl:literal )? $( flags[$($fl:ident),+] )? ;
    )*) => {
        pub const ENDPOINTS: &[Endpoint] = &[
            $( Endpoint {
                method: stringify!($m),
                path: $path,
                gate: $g,
                summary: $sum,
                request: opt_str!($($req)? $($opt)?),
                request_optional: is_given!($($opt)?),
                raw_body: opt_raw!($($raw)?),
                response: opt_resp!($(($res, false))? $(($rl, true))?),
                flags: &[ $($( crate::gate::Flag::$fl ),+)? ],
            } ),*
        ];

        pub fn routes() -> Router<Arc<AppState>> {
            Router::new()
            $( .route($path, method_fn!($m, $h)) )*
        }
    };
}

api! {
    GET "/api/v1/health" => c::health, Public, "Kiểm tra máy chủ đang chạy" res "HealthOut";
    GET "/api/v1/openapi.json" => c::openapi, Public, "Đặc tả OpenAPI";
    GET "/api/v1/data-files" => c::list_data_files, Public, "Danh sách dữ liệu kế toán" res_list "DataFileOut";
    GET "/api/v1/setup/rule-packages" => c::rule_packages, Public, "Các chế độ kế toán chọn được khi tạo dữ liệu" res_list "RulePackageOut";
    POST "/api/v1/setup/data-files" => c::create_data_file, Public, "Tạo dữ liệu kế toán mới" req "CreateDataInput" res "CreatedDataOut";
    GET "/api/v1/start/info" => sx::info, Public, "Màn hình khởi động: phiên bản, máy chủ có chia sẻ trong mạng LAN không, máy đang hỏi được làm gì" res "StartInfoOut";
    PUT "/api/v1/start/lan" => sx::set_lan, Public, "Bật, tắt chia sẻ dữ liệu trong mạng LAN (chỉ trên máy chủ; áp dụng khi chạy lại VAB)" req "LanInput" res "StartInfoOut";
    PUT "/api/v1/start/icon" => sx::set_icon, Public, "Chọn biểu tượng VAB (chỉ trên máy chủ; trên Windows tạo lại lối tắt trên màn hình nền)" req "IconInput" res "StartInfoOut";
    POST "/api/v1/start/probe" => sx::probe, Public, "Kiểm tra một máy chủ VAB khác trong mạng LAN (chỉ từ máy chủ)" req "ProbeInput" res "ProbeOut";
    GET "/api/v1/start/servers" => sx::servers, Public, "Máy chủ VAB đã kết nối gần đây, cất trên máy này" res_list "SavedServer";
    PUT "/api/v1/start/servers" => sx::save_servers, Public, "Cất danh sách máy chủ VAB đã kết nối (chỉ trên máy này)" req "ServersInput" res_list "SavedServer";
    GET "/api/v1/setup/backups" => sx::backups, Public, "Các bản sao lưu có trong thư mục sao lưu của máy chủ (chỉ trên máy chủ)" res_list "ServerBackupOut";
    POST "/api/v1/setup/backups/{file}/open" => sx::open_backup, Public, "Mở dữ liệu từ một bản sao lưu có trên máy chủ (chỉ trên máy chủ)" body Empty res "UploadRestoreOut";
    POST "/api/v1/auth/login" => c::login, Public, "Đăng nhập" req "LoginBody" res "LoginOut";
    POST "/api/v1/auth/logout" => c::logout, Auth, "Đăng xuất" body Empty res "OkOut";
    POST "/api/v1/auth/change-password" => c::change_password, Auth, "Đổi mật khẩu" req "ChangePw" res "LoginOut";
    GET "/api/v1/auth/me" => c::me, Auth, "Người dùng hiện tại và quyền" res "MeOut";
    GET "/api/v1/users" => c::list_users, Perm(F::Users, A::USE), "Danh sách người dùng" res_list "UserRow";
    POST "/api/v1/users" => c::create_user, Perm(F::Users, A::CREATE), "Thêm người dùng" req "NewUserInput" res "CreatedIdOut" flags[Idem];
    PUT "/api/v1/users/{id}" => c::update_user, Perm(F::Users, A::EDIT), "Sửa, ngừng sử dụng người dùng" req "UpdateUser" res "OkOut";
    POST "/api/v1/users/{id}/reset-password" => c::reset_user_password, Perm(F::Users, A::EDIT), "Đặt mật khẩu tạm cho người dùng quên mật khẩu (buộc đổi khi đăng nhập)" body Empty res "TempPasswordOut";
    GET "/api/v1/roles" => c::list_roles, Perm(F::Roles, A::USE), "Danh sách vai trò và quyền" res_list "RoleRow";
    PUT "/api/v1/roles/{code}" => c::set_role, Perm(F::Roles, A::EDIT), "Sửa quyền của vai trò" req "RoleBody" res "OkOut";
    GET "/api/v1/accounts" => c::list_accounts, Perm(F::Accounts, A::USE), "Hệ thống tài khoản" res_list "Account";
    POST "/api/v1/accounts" => c::add_account, Perm(F::Accounts, A::CREATE), "Thêm tài khoản con" req "NewAccountInput" res "Account" flags[Idem];
    PUT "/api/v1/accounts/{id}" => po::update_account, Perm(F::Accounts, A::EDIT), "Sửa thông số tài khoản (tính chất, đối tượng, ngoại tệ, chiều bắt buộc)" req "UpdateAccountInput" res "Account";
    GET "/api/v1/settings/policies" => po::list_policies, Perm(F::Settings, A::USE), "Chính sách kế toán (chặn hoặc cho phép)" res_list "PolicyView";
    PUT "/api/v1/settings/policies/{key}" => po::set_policy, Perm(F::Settings, A::EDIT), "Đặt chế độ chặn hoặc cho phép của một chính sách kế toán" req "PolicyInput" res "PolicyView";
    GET "/api/v1/accounts/{id}/object-split" => po::object_split, Perm(F::Accounts, A::USE), "Số dư chưa gắn đối tượng phải chia trước khi bật theo dõi theo đối tượng (?object_kind=) (DM-02)" res "ObjectSplitView" flags[CompanyOnly];
    POST "/api/v1/accounts/{id}/object-split" => po::apply_object_split, Perm(F::Accounts, A::EDIT), "Chia số dư cho đối tượng bằng một chứng từ rồi bật theo dõi theo đối tượng (DM-02)" req "ObjectSplitInput" res "Account" flags[Idem, CompanyOnly];
    PUT "/api/v1/accounts/{id}/active" => c::set_account_active, Perm(F::Accounts, A::EDIT), "Ngừng hoặc dùng lại tài khoản" req "ActiveBody" res "OkOut";
    GET "/api/v1/objects" => c::list_objects, Perm(F::Objects, A::USE), "Danh sách đối tượng" res_list "AccountingObject";
    POST "/api/v1/objects" => c::add_object, Perm(F::Objects, A::CREATE), "Thêm đối tượng" req "NewObjectInput" res "AccountingObject" flags[Idem];
    PUT "/api/v1/objects/{id}" => c::update_object, Perm(F::Objects, A::EDIT), "Sửa đối tượng" req "UpdateObjectInput" res "AccountingObject";
    PUT "/api/v1/objects/{id}/active" => c::set_object_active, Perm(F::Objects, A::EDIT), "Ngừng hoặc dùng lại đối tượng" req "ActiveBody" res "OkOut";
    PUT "/api/v1/objects/{id}/roles" => c::set_object_roles, Perm(F::Objects, A::EDIT), "Đặt lại vai trò đối tượng (Lô 86)" req "ObjectRolesInput" res "AccountingObject";
    GET "/api/v1/currencies" => c::list_currencies, Perm(F::Currencies, A::USE), "Danh sách tiền tệ" res_list "Currency";
    POST "/api/v1/currencies" => xh::save_currency, Perm(F::Currencies, A::CREATE), "Thêm hoặc sửa một loại tiền" req "CurrencyInput" res "Currency" flags[Idem];
    GET "/api/v1/exchange-rates" => c::list_rates, Perm(F::Currencies, A::USE), "Bảng tỷ giá" res_list "ExchangeRateRow";
    GET "/api/v1/me/prefs" => aps::my_prefs, Auth, "Tùy chọn cá nhân của người đang đăng nhập: cách xem lưới, kỳ làm việc (A-22, BC-12)";
    PUT "/api/v1/me/prefs/{key}" => aps::put_my_pref, Auth, "Lưu một tùy chọn cá nhân (grid, period); giá trị rỗng là xóa" req "AppSettingInput" res "OkOut";
    GET "/api/v1/me/keep-session" => aps::keep_session, Auth, "Dữ liệu này có cho giữ phiên khi tải lại trang không (CH-03, mặc định tắt)" res "KeepSessionOut";
    DELETE "/api/v1/exchange-rates/{currency}/{date}" => c::delete_rate, Perm(F::Currencies, A::EDIT), "Xóa một dòng tỷ giá nhập nhầm; chứng từ đã lập giữ tỷ giá đã ghi (DM-08)" res "OkOut";
    PUT "/api/v1/exchange-rates" => c::set_rate, Perm(F::Currencies, A::EDIT), "Nhập tỷ giá theo ngày" req "RateBody" res "OkOut";
    PUT "/api/v1/number-rules/{code}" => c::update_number_rule, Perm(F::NumberRules, A::EDIT), "Sửa quy tắc đánh số" req "RuleBody" res "OkOut";
    GET "/api/v1/vouchers" => b::list_vouchers, Auth, "Danh sách chứng từ" res_list "VoucherRow" flags[ReadsLedger];
    POST "/api/v1/vouchers" => b::create_voucher, Auth, "Lập chứng từ (Idempotency-Key; copied_from: mã chứng từ gốc khi lập bằng Sao chép)" req "VoucherInput" res "VoucherView" flags[Idem];
    GET "/api/v1/vouchers/grid" => lst::voucher_grid, Auth, "Danh sách chứng từ lọc, sắp, cộng ở lõi (theo chứng từ hoặc dòng hạch toán)" res "GridPage" flags[ReadsLedger];
    GET "/api/v1/view-templates" => lst::list_templates, Auth, "Mẫu hiển thị dùng chung và cá nhân của một màn" res_list "ViewTemplateView";
    POST "/api/v1/view-templates" => lst::create_template, Auth, "Lưu mẫu hiển thị (dùng chung cần quyền Mẫu hiển thị dùng chung)" req "ViewTemplateInput" res "ViewTemplateView" flags[Idem];
    GET "/api/v1/view-templates/default" => lst::get_default, Auth, "Mẫu mở đầu tiên của một màn" res "ViewDefaultInput";
    PUT "/api/v1/view-templates/default" => lst::set_default, Auth, "Chọn mẫu mở đầu tiên của một màn" req "ViewDefaultInput" res "ViewDefaultInput";
    PUT "/api/v1/view-templates/{id}" => lst::update_template, Auth, "Sửa mẫu hiển thị (gửi kèm phiên bản)" req "ViewTemplateInput" res "ViewTemplateView";
    DELETE "/api/v1/view-templates/{id}" => lst::delete_template, Auth, "Xóa mẫu hiển thị (lấy lại được)" res "ViewTemplateView";
    GET "/api/v1/view-templates/{id}/history" => lst::template_history, Auth, "10 bản gần nhất của mẫu" res_list "ViewTemplateVersion";
    POST "/api/v1/view-templates/{id}/restore/{version}" => lst::restore_template, Auth, "Lấy lại một bản cũ của mẫu" body Empty res "ViewTemplateView" flags[Idem];
    GET "/api/v1/vouchers/next-no" => b::next_no, Auth, "Số chứng từ gợi ý" res "VoucherNoOut";
    POST "/api/v1/vouchers/save-and-post" => b::save_and_post, Auth, "Cất và ghi sổ" req "VoucherInput" res "VoucherView" flags[Idem];
    GET "/api/v1/vouchers/{id}" => b::get_voucher, Auth, "Chứng từ kèm thao tác cho phép" res "VoucherView" flags[ReadsLedger];
    PUT "/api/v1/vouchers/{id}" => b::update_voucher, Auth, "Sửa chứng từ nháp" req "VoucherInput" res "VoucherView";
    DELETE "/api/v1/vouchers/{id}" => b::delete_voucher, Auth, "Xóa chứng từ nháp" res "OkOut";
    GET "/api/v1/vouchers/{id}/branch" => br::voucher_branch, Auth, "Chi nhánh của chứng từ (DM18; quyền xem đúng loại chứng từ)" res "VoucherBranchView";
    PUT "/api/v1/vouchers/{id}/branch" => br::set_voucher_branch, Auth, "Đổi chi nhánh của chứng từ chưa ghi sổ (quyền sửa đúng loại chứng từ); rỗng là trụ sở chính" req "BranchPick" res "VoucherBranchView";
    GET "/api/v1/branches" => br::list_branches, Auth, "Cơ cấu tổ chức: các chi nhánh, trụ sở chính trước (DM18)" res_list "BranchView";
    POST "/api/v1/branches" => br::save_branch, Perm(F::Settings, A::EDIT), "Thêm hoặc sửa chi nhánh (sửa khi có id)" req "BranchInput" res "BranchView" flags[Idem];
    DELETE "/api/v1/branches/{code}" => br::delete_branch, Perm(F::Settings, A::EDIT), "Xóa chi nhánh chưa có chứng từ, không có đơn vị trực thuộc" res "OkOut";
    GET "/api/v1/branches/current" => br::current_branch, Auth, "Chi nhánh làm việc của tôi: chứng từ tôi lập thuộc chi nhánh này" res "BranchView";
    PUT "/api/v1/branches/current" => br::set_current_branch, Auth, "Đổi chi nhánh làm việc của tôi" req "BranchPick" res "BranchView";
    GET "/api/v1/user-branches" => br::list_user_branches, Admin, "Chi nhánh của từng người dùng (SEC-008)" res_list "UserBranchesView";
    PUT "/api/v1/user-branches/{id}" => br::set_user_branches, Admin, "Gán chi nhánh cho một người dùng: mọi chi nhánh, hoặc từng chi nhánh theo mã; có hiệu lực từ yêu cầu kế tiếp" req "UserBranchesInput" res "UserBranchesView";
    GET "/api/v1/account-pairs/rules" => cap::rules, Perm(F::Accounts, A::USE), "Quy tắc cặp tài khoản Nợ/Có của chứng từ" res_list "PairRule";
    POST "/api/v1/account-pairs/rules" => cap::add_rule, Perm(F::AccountOverride, A::APPROVE), "Thêm quy tắc cặp tài khoản" req "PairRuleInput" res "PairRule" flags[Idem];
    PUT "/api/v1/account-pairs/rules/{id}" => cap::update_rule, Perm(F::AccountOverride, A::APPROVE), "Sửa quy tắc cặp tài khoản; quy tắc có sẵn chỉ đổi mức và lời báo" req "PairRuleInput" res "PairRule";
    DELETE "/api/v1/account-pairs/rules/{id}" => cap::delete_rule, Perm(F::AccountOverride, A::APPROVE), "Xóa quy tắc do đơn vị thêm" res "OkOut";
    POST "/api/v1/account-pairs/check" => cap::check, Perm(F::Accounts, A::USE), "So các cặp tài khoản đang nhập với quy tắc" req "PairCheckInput" res_list "PairFinding";
    GET "/api/v1/account-pairs/scan" => cap::scan, Perm(F::Reports, A::USE), "Dò chứng từ đã ghi sổ có cặp tài khoản khớp quy tắc cảnh báo hoặc chặn (?from=&to=)" res_list "PairFinding";
    GET "/api/v1/cash-items" => mt::list_cash_items, Auth, "Danh mục mục thu, chi và chỉ tiêu B03 của từng mục (DM25)" res_list "CashItemView";
    POST "/api/v1/cash-items" => mt::save_cash_item, Perm(F::Settings, A::EDIT), "Thêm hoặc sửa mục thu chi (sửa khi có id)" req "CashItemInput" res "CashItemView" flags[Idem];
    DELETE "/api/v1/cash-items/{code}" => mt::delete_cash_item, Perm(F::Settings, A::EDIT), "Xóa mục thu chi chưa gắn chứng từ" res "OkOut";
    GET "/api/v1/cash-items/lines" => dr::cash_item_lines, Auth, "Chi tiết thu chi của một mục (?cash_item=&from=&to=; 'chưa gắn' là chứng từ chưa gắn mục), quyền sổ quỹ hoặc báo cáo" res "DetailReport" flags[ReadsLedger];
    GET "/api/v1/cash-items/summary" => mt::cash_item_summary, Auth, "Tổng hợp thu chi theo mục (?from=&to=), quyền sổ quỹ hoặc báo cáo" res_list "CashItemSummaryRow" flags[ReadsLedger];
    GET "/api/v1/vouchers/{id}/cash-item" => mt::voucher_cash_item, Auth, "Mục thu chi của chứng từ (quyền xem chứng từ thu, chi hoặc nghiệp vụ khác)" res "VoucherCashItemView";
    PUT "/api/v1/vouchers/{id}/cash-item" => mt::set_voucher_cash_item, Auth, "Gắn hoặc bỏ mục thu chi của chứng từ chưa ghi sổ (quyền sửa chứng từ)" req "CashItemPick" res "VoucherCashItemView";
    POST "/api/v1/vouchers/{id}/renumber" => b::renumber_voucher, Auth, "Đổi số chứng từ (đã ghi sổ: cần quyền bỏ ghi, lý do, kỳ còn mở; sổ cái giữ số lúc ghi)" req "RenumberInput" res "VoucherView" flags[Idem];
    POST "/api/v1/vouchers/{id}/actions/{action}" => b::voucher_action, Auth, "Gửi duyệt, trả lại, duyệt, ghi sổ, bỏ ghi, hủy (cancel: cặp bút toán vô hiệu cùng ngày gốc)" opt_req "ActionBody" res "VoucherView" flags[Idem];
    GET "/api/v1/vouchers/{id}/cancel-check" => b::cancel_check, Auth, "Hộp xác nhận hủy: việc bị gỡ cùng, lý do bị chặn" res "CancelCheck" flags[ReadsLedger];
    GET "/api/v1/vouchers/{id}/copy" => b::voucher_copy, Auth, "Nội dung cho form sao chép chứng từ (ngày hôm nay, chưa lưu gì; cần quyền Xem và Thêm loại chứng từ)" res "VoucherCopy" flags[ReadsLedger];
    GET "/api/v1/vouchers/{id}/history" => b::voucher_history, Auth, "Lịch sử một chứng từ: lập, sửa, ghi sổ, bỏ ghi, đổi số, hủy" res_list "HistoryRow" flags[ReadsLedger];
    POST "/api/v1/vouchers/{id}/reversal" => b::voucher_reversal, Auth, "Lập chứng từ đảo ở kỳ đang mở cho chứng từ đã ghi sổ thuộc kỳ đã khóa (kỳ gốc còn mở thì 409 reversal_period_open)" req "ReversalInput" res "VoucherView" flags[Idem];
    POST "/api/v1/vouchers/copy" => b::vouchers_copy, Auth, "Sao chép nhiều chứng từ lập tay thành nháp cùng một ngày; chứng từ không chép được nằm trong skipped kèm lý do" req "BulkCopyInput" res "BulkCopyOut" flags[Idem];
    GET "/api/v1/vouchers/cancelled" => b::list_cancelled, Auth, "Chứng từ đã hủy (quyền Nhật ký thấy tất cả, người khác thấy chứng từ mình lập hoặc mình hủy)" res_list "CancelledRow" flags[ReadsLedger];
    GET "/api/v1/system/convert-cancelled" => b::convert_preview, Perm(F::PeriodUnlock, A::CREATE), "Xem trước chuyển chứng từ đã đảo theo cách cũ sang đã hủy (quản trị dữ liệu, kế toán trưởng)" res "ConvertReport" flags[CompanyOnly];
    POST "/api/v1/system/convert-cancelled" => b::convert_apply, Perm(F::PeriodUnlock, A::CREATE), "Chuyển chứng từ đã đảo theo cách cũ sang đã hủy (quản trị dữ liệu, kế toán trưởng)" body Empty res "ConvertReport" flags[Idem, CompanyOnly];
    GET "/api/v1/periods" => b::list_periods, Auth, "Danh sách kỳ kế toán" res_list "Period";
    GET "/api/v1/periods/lock-date" => xh::lock_date, Auth, "Ngày khóa sổ hiện tại" res "LockDateView";
    GET "/api/v1/periods/lock-date/check" => xh::lock_date_check, Perm(F::PeriodLock, A::USE), "Việc còn lại trước khi khóa sổ đến ngày ?date=, gộp mọi tháng sẽ khóa" res "LockDateCheck" flags[CompanyOnly, ReadsLedger];
    POST "/api/v1/periods/lock-date" => xh::lock_to_date, Perm(F::PeriodLock, A::CREATE), "Khóa sổ đến hết một ngày bất kỳ (từ chối khi kiểm tra CHẶN không đạt, hoặc còn cảnh báo chưa xác nhận)" req "LockDateInput" res "LockDateResult" flags[Idem, CompanyOnly];
    POST "/api/v1/periods/unlock-date" => xh::unlock_to_date, Perm(F::PeriodUnlock, A::CREATE), "Mở khóa sổ: lùi ngày khóa về một ngày sớm hơn, một lý do cho mọi kỳ" req "LockDateInput" res "LockDateResult" flags[Idem, CompanyOnly];
    GET "/api/v1/periods/{id}/pre-close-check" => b::pre_close_check, Auth, "Kiểm tra trước khóa sổ của một kỳ (PC-01…PC-12; quyền xem kỳ hoặc báo cáo)" res "PreCloseReport" flags[CompanyOnly];
    POST "/api/v1/periods/{id}/lock" => b::lock_period, Perm(F::PeriodLock, A::CREATE), "Khóa kỳ (từ chối khi kiểm tra CHẶN không đạt; body tùy chọn { reason } ghi vào nhật ký)" opt_req "ActionBody" res "LockResult" flags[Idem, CompanyOnly];
    POST "/api/v1/periods/{id}/unlock" => b::unlock_period, Perm(F::PeriodUnlock, A::CREATE), "Mở khóa kỳ (có lý do)" opt_req "ActionBody" res "Period" flags[Idem, CompanyOnly];
    GET "/api/v1/years" => b::list_years, Perm(F::Reports, A::USE), "Danh sách năm tài chính" res_list "FiscalYear";
    POST "/api/v1/years/{id}/close" => b::close_year, Perm(F::PeriodLock, A::CREATE), "Khóa năm và sang năm mới" body Empty res "YearCloseResult" flags[Idem, CompanyOnly];
    GET "/api/v1/opening" => b::get_opening, Perm(F::OpeningBalance, A::USE), "Số dư đầu kỳ hiện có, tồn kho đầu kỳ và đối chiếu" res "OpeningView" flags[CompanyOnly, ReadsLedger];
    POST "/api/v1/opening" => b::set_opening, Perm(F::OpeningBalance, A::CREATE), "Nhập số dư đầu (replace=all|accounts, reason khi sổ đã có phát sinh, preview để xem trước)" req "OpeningBody" res "OpeningOut" flags[Idem, CompanyOnly];
    GET "/api/v1/fx-revaluation/docs" => fxr::list, Perm(F::FxRevaluation, A::USE), "Danh sách phiếu đánh giá lại ngoại tệ (?from=&to=&status=&q=)" res "FxDocList" flags[CompanyOnly, ReadsLedger];
    GET "/api/v1/fx-revaluation/docs/{id}" => fxr::get, Perm(F::FxRevaluation, A::USE), "Một phiếu đánh giá lại: phiếu đã ghi trả số đã lưu, phiếu chưa ghi tính lại theo sổ" res "FxDocView" flags[CompanyOnly, ReadsLedger];
    POST "/api/v1/fx-revaluation/plan" => fxr::plan, Perm(F::FxRevaluation, A::USE), "Tính thử theo ngày, tỷ giá và các khoản không chọn; không ghi gì" req "FxDocInput" res "FxPlanView" flags[CompanyOnly, ReadsLedger];
    POST "/api/v1/fx-revaluation/docs" => fxr::create, Perm(F::FxRevaluation, A::CREATE), "Cất phiếu đánh giá lại mới (chưa ghi sổ)" req "FxDocInput" res "FxDocView" flags[Idem, CompanyOnly];
    PUT "/api/v1/fx-revaluation/docs/{id}" => fxr::update, Perm(F::FxRevaluation, A::EDIT), "Sửa phiếu chưa ghi sổ (kèm version đã đọc)" req "FxDocInput" res "FxDocView" flags[CompanyOnly];
    DELETE "/api/v1/fx-revaluation/docs/{id}" => fxr::remove, Perm(F::FxRevaluation, A::DELETE), "Xóa phiếu chưa từng ghi sổ" res "OkOut" flags[CompanyOnly];
    POST "/api/v1/fx-revaluation/docs/{id}/post" => fxr::post, Perm(F::FxRevaluation, A::POST), "Ghi sổ phiếu đúng bản đang xem (version, plan_hash)" req "FxPostInput" res "FxDocView" flags[Idem, CompanyOnly];
    POST "/api/v1/fx-revaluation/docs/{id}/unpost" => fxr::unpost, Perm(F::FxRevaluation, A::UNPOST), "Bỏ ghi phiếu: lập bút toán đảo, phiếu giữ nguyên số (có lý do, ngày chưa khóa)" req "FxUnpostInput" res "FxDocView" flags[Idem, CompanyOnly];
    GET "/api/v1/fx-revaluation/state" => fxr::state, Auth, "Trạng thái đánh giá lại tại một ngày (?date=; quyền Đánh giá lại ngoại tệ hoặc xem báo cáo tài chính)" res "FxStateView" flags[CompanyOnly, ReadsLedger];
    GET "/api/v1/fx-revaluation/exclusions" => fxr::exclusions, Perm(F::FxRevaluation, A::USE), "Phần không đánh giá lại đã khai" res_list "FxExclusionView" flags[CompanyOnly];
    POST "/api/v1/fx-revaluation/exclusions" => fxr::add_exclusion, Perm(F::FxRevaluation, A::EDIT), "Khai phần nợ phải thu đã trích dự phòng không đánh giá lại" req "FxExclusionInput" res "FxExclusionView" flags[Idem, CompanyOnly];
    DELETE "/api/v1/fx-revaluation/exclusions/{id}" => fxr::remove_exclusion, Perm(F::FxRevaluation, A::EDIT), "Bỏ một khai phần không đánh giá lại" res "OkOut" flags[CompanyOnly];
    GET "/api/v1/fx-revaluation/settings" => fxr::settings, Perm(F::FxRevaluation, A::USE), "Cách ghi chênh lệch: bù trừ (net) hoặc ghi gộp (direct)" res "FxRevalSettings" flags[CompanyOnly];
    PUT "/api/v1/fx-revaluation/settings" => fxr::save_settings, Perm(F::FxRevaluation, A::POST), "Đổi cách ghi chênh lệch đánh giá lại" req "FxRevalSettings" res "FxRevalSettings" flags[CompanyOnly];
    GET "/api/v1/closing/fx-revaluation" => b::fx_preview, Perm(F::PeriodClosing, A::USE), "Xem trước đánh giá lại ngoại tệ" res "FxPreview" flags[CompanyOnly, ReadsLedger];
    POST "/api/v1/closing/fx-revaluation-413" => b::fx_post_413, Perm(F::PeriodClosing, A::CREATE), "Ghi đánh giá lại ngoại tệ qua TK 413 rồi kết chuyển chênh lệch thuần sang 515 hoặc 635" req "DateBody" res "FxPreview" flags[Idem, CompanyOnly];
    POST "/api/v1/closing/fx-revaluation/cancel" => xh::fx_cancel, Perm(F::PeriodClosing, A::CREATE), "Hủy lần đánh giá lại ngoại tệ muộn nhất còn hiệu lực (có lý do, ngày chưa khóa)" req "ClosingCancelInput" res "FxCancelOut" flags[Idem, CompanyOnly];
    POST "/api/v1/closing/fx-revaluation" => b::fx_post, Perm(F::PeriodClosing, A::CREATE), "Ghi đánh giá lại ngoại tệ" req "DateBody" res "FxPreview" flags[Idem, CompanyOnly];
    GET "/api/v1/closing/rules" => xh::closing_rules, Perm(F::PeriodClosing, A::USE), "Cặp kết chuyển cuối kỳ đang dùng" res "ClosingRulesView" flags[CompanyOnly];
    PUT "/api/v1/closing/rules" => xh::save_closing_rules, Perm(F::PeriodClosing, A::CREATE), "Sửa cặp kết chuyển cuối kỳ, hoặc về mặc định của gói quy tắc" req "ClosingRulesInput" res "ClosingRulesView" flags[CompanyOnly];
    GET "/api/v1/closing/preview" => b::closing_preview, Perm(F::PeriodClosing, A::USE), "Xem trước kết chuyển" res "ClosingPreview" flags[CompanyOnly, ReadsLedger];
    POST "/api/v1/closing" => b::closing_post, Perm(F::PeriodClosing, A::CREATE), "Ghi kết chuyển" req "RangeBody" res "ClosingPreview" flags[Idem, CompanyOnly];
    POST "/api/v1/closing/cancel" => xh::closing_cancel, Perm(F::PeriodClosing, A::CREATE), "Hủy lần kết chuyển mới nhất còn hiệu lực (có lý do, kỳ còn mở)" req "ClosingCancelInput" res "ClosingCancelOut" flags[Idem, CompanyOnly];
    GET "/api/v1/reports/print-header" => b::print_header, Perm(F::Reports, A::USE), "Đầu trang (đơn vị) và người ký để in báo cáo" res "PrintHeader";
    GET "/api/v1/reports/dashboard" => b::dashboard, Perm(F::Reports, A::USE), "Bàn làm việc có chỉ số: tiền, công nợ, doanh thu – chi phí theo tháng (?as_of=&months=)" res "Dashboard" flags[ReadsLedger];
    GET "/api/v1/reports/trial-balance" => b::trial_balance, Perm(F::Reports, A::USE), "Bảng cân đối số phát sinh" res "TrialBalance" flags[ReadsLedger];
    GET "/api/v1/reports/by-dimension" => b::by_dimension, Perm(F::Reports, A::USE), "Phát sinh theo chiều phân tích (?kind=&from=&to=&prefix=)" res "DimensionReport" flags[ReadsLedger];
    GET "/api/v1/reports/journal" => b::journal, Perm(F::Reports, A::USE), "Sổ Nhật ký chung S03a-DN" res "Journal" flags[ReadsLedger];
    GET "/api/v1/reports/ledger" => b::ledger, Perm(F::Reports, A::USE), "Sổ Cái S03b-DN" res "LedgerBook" flags[ReadsLedger];
    GET "/api/v1/reports/detail-ledger" => b::detail_ledger, Perm(F::Reports, A::USE), "Sổ chi tiết tài khoản S38-DN" res_list "ObjectBook" flags[ReadsLedger];
    GET "/api/v1/reports/detail-lines" => dr::detail_lines, Perm(F::Reports, A::USE), "Chi tiết phát sinh đứng sau một dòng báo cáo tổng hợp (?account= một hoặc nhiều đầu TK cách nhau dấu phẩy, from, to, object, department, expense_item, project, contract, cost_object, statistic, order, buyer; giá trị 'chưa gắn' lấy dòng không gắn; turnover=1 bỏ số dư đầu và kết chuyển; incurred=1 bỏ bút toán của các lần tính giá thành công trình)" res "DetailReport" flags[ReadsLedger];
    GET "/api/v1/reports/debt-detail" => dr::debt_detail, Perm(F::DebtReports, A::USE), "Sổ chi tiết công nợ 131, 331 theo đối tượng, kèm phần chưa gắn đối tượng (?account=&from=&to=&object=&order=&contract=&project=&buyer=)" res_list "ObjectBook" flags[ReadsLedger];
    GET "/api/v1/reports/debt-invoices" => dr::debt_invoices, Perm(F::DebtReports, A::USE), "Chi tiết công nợ 131, 331 theo hóa đơn đến một ngày, khớp báo cáo tuổi nợ (?account=&as_of=&object=)" res "DebtInvoices" flags[ReadsLedger];
    GET "/api/v1/reports/statements/{code}" => b::statement_preview, Perm(F::FinancialStatements, A::USE), "Xem B01, B02" res "StatementResult" flags[ReadsLedger];
    POST "/api/v1/reports/statements/{code}" => b::statement_run, Perm(F::FinancialStatements, A::CREATE), "Lập và lưu B01, B02" req "RangeBody" res "StatementRunOut" flags[Idem, ReadsLedger];
    GET "/api/v1/reports/notes-b09" => b::notes_b09, Perm(F::FinancialStatements, A::USE), "Thuyết minh B09: bảng số liệu tự động từ sổ cái" res "NotesForm" flags[CompanyOnly, ReadsLedger];
    GET "/api/v1/reports/notes-b09/text" => b::notes_text, Perm(F::FinancialStatements, A::USE), "Thuyết minh B09: phần chữ (khung, chữ đã lưu, gợi ý)" res "NoteTextForm" flags[CompanyOnly, ReadsLedger];
    PUT "/api/v1/reports/notes-b09/text/{section}" => b::notes_text_save, Perm(F::FinancialStatements, A::CREATE), "Lưu hoặc xóa chữ của một mục thuyết minh B09" req "NoteTextSave" res "NoteTextForm" flags[CompanyOnly];
    POST "/api/v1/reports/notes-b09/copy-text" => b::notes_text_copy, Perm(F::FinancialStatements, A::CREATE), "Chép chữ thuyết minh B09 từ năm khác sang năm đang soạn" req "NoteTextCopy" res "NoteTextCopied" flags[Idem, CompanyOnly];
    POST "/api/v1/reports/notes-b09a/copy-text" => b::notes_b09a_copy, Perm(F::FinancialStatements, A::CREATE), "Chép chữ thuyết minh chọn lọc B 09a từ kỳ giữa niên độ khác sang kỳ đang soạn" req "InterimNoteTextCopy" res "InterimNotesCopied" flags[Idem, CompanyOnly];
    GET "/api/v1/reports/notes-b09a" => b::notes_b09a, Perm(F::FinancialStatements, A::USE), "Thuyết minh chọn lọc giữa niên độ B 09a: khung, chữ đã lưu của kỳ, gợi ý, bảng vốn chủ sở hữu" res "InterimNotesForm" flags[CompanyOnly, ReadsLedger];
    PUT "/api/v1/reports/notes-b09a/text/{section}" => b::notes_b09a_save, Perm(F::FinancialStatements, A::CREATE), "Lưu hoặc xóa chữ của một mục thuyết minh chọn lọc B 09a" req "InterimNoteTextSave" res "InterimNotesForm" flags[CompanyOnly];
    GET "/api/v1/reports/statement-runs" => b::statement_runs, Perm(F::FinancialStatements, A::USE), "Các lần lập BCTC đã lưu, mới nhất trước (tối đa 200; ?code= để lọc)" res_list "StatementRunInfo" flags[ReadsLedger];
    GET "/api/v1/reports/statement-runs/{id}" => b::statement_run_get, Perm(F::FinancialStatements, A::USE), "In lại báo cáo đã lập" res "StatementRunGet" flags[ReadsLedger];
    GET "/api/v1/reports/export/{kind}" => ex::export, Perm(F::Reports, A::PRINT), "Xuất Excel: trial-balance, journal, ledger, by-dimension, deposit-book, deposit-summary, cash-book, vat-input, vat-output, gtgt01, tndn03, kk05, qtt05, s61, b09, b09a, B01, B02, B03" flags[ReadsLedger];
    GET "/api/v1/import/template/{kind}" => im::template, Auth, "Tải tệp Excel mẫu để nhập";
    POST "/api/v1/import/rates" => im::import_rates, Perm(F::Currencies, A::EDIT), "Nhập tỷ giá từ Excel" body File res "ImportedOut" flags[Idem];
    GET "/api/v1/bank-accounts" => ba::list_bank_accounts, Perm(F::Objects, A::USE), "Danh mục tài khoản ngân hàng" res_list "BankAccountRow";
    POST "/api/v1/bank-accounts" => ba::add_bank_account, Perm(F::Objects, A::CREATE), "Thêm tài khoản ngân hàng (gắn với một TK 112x lá)" req "NewBankAccountInput" res "BankAccountRow" flags[Idem];
    PUT "/api/v1/bank-accounts/{id}" => ba::update_bank_account, Perm(F::Objects, A::EDIT), "Sửa tài khoản ngân hàng" req "UpdateBankAccountInput" res "BankAccountRow";
    PUT "/api/v1/bank-accounts/{id}/active" => ba::set_bank_account_active, Perm(F::Objects, A::EDIT), "Ngừng hoặc dùng lại tài khoản ngân hàng" req "ActiveBody" res "OkOut";
    GET "/api/v1/reports/deposit-book" => ba::deposit_book, Perm(F::CashBooks, A::USE), "Sổ tiền gửi ngân hàng S08-DN của một tài khoản ngân hàng (?bank_account=&from=&to=)" res "DepositBook" flags[ReadsLedger];
    GET "/api/v1/cash-counts" => cc::list_cash_counts, Perm(F::CashBooks, A::USE), "Biên bản kiểm kê quỹ tiền mặt (?from=&to=)" res_list "CashCountView" flags[ReadsLedger];
    GET "/api/v1/cash-counts/book-balance" => cc::cash_book_balance, Perm(F::CashBooks, A::USE), "Số dư sổ cái của tài khoản quỹ tại một ngày (?gl_account=&date=)" res "CashBookBalance" flags[ReadsLedger];
    POST "/api/v1/cash-counts" => cc::add_cash_count, Perm(F::CashPayment, A::CREATE), "Lập biên bản kiểm kê quỹ (nháp)" req "CashCountInput" res "CashCountView" flags[Idem];
    GET "/api/v1/cash-counts/{id}" => cc::get_cash_count, Perm(F::CashBooks, A::USE), "Một biên bản kiểm kê quỹ" res "CashCountView" flags[ReadsLedger];
    PUT "/api/v1/cash-counts/{id}" => cc::update_cash_count, Perm(F::CashPayment, A::EDIT), "Sửa biên bản kiểm kê quỹ nháp" req "CashCountInput" res "CashCountView";
    POST "/api/v1/cash-counts/{id}/confirm" => cc::confirm_cash_count, Perm(F::CashPayment, A::POST), "Chốt biên bản: lấy số dư sổ, ghi chứng từ thừa/thiếu quỹ" body Empty res "CashCountView" flags[Idem];
    POST "/api/v1/cash-counts/{id}/cancel" => cc::cancel_cash_count, Perm(F::CashPayment, A::EDIT), "Hủy biên bản (đã chốt thì đảo chứng từ; cần lý do)" req "CashCancelInput" res "CashCountView" flags[Idem];
    GET "/api/v1/cash-counts/{id}/export" => cc::export_cash_count, Perm(F::CashBooks, A::PRINT), "Xuất Excel biên bản kiểm kê quỹ" flags[ReadsLedger];
    GET "/api/v1/reports/cash-book" => cc::cash_book, Perm(F::CashBooks, A::USE), "Sổ quỹ tiền mặt S07-DN (?gl_account=&from=&to=)" res "CashBook" flags[ReadsLedger];
    GET "/api/v1/reports/deposit-summary" => ba::deposit_summary, Perm(F::CashBooks, A::USE), "Tổng hợp tiền gửi theo tài khoản ngân hàng (?from=&to=)" res "DepositSummary" flags[ReadsLedger];
    GET "/api/v1/dimensions" => dm::list_dimensions, Perm(F::Objects, A::USE), "Danh mục chiều phân tích (?kind=)" res_list "DimensionValue";
    POST "/api/v1/dimensions" => dm::add_dimension, Perm(F::Objects, A::CREATE), "Thêm giá trị chiều phân tích" req "NewDimensionInput" res "DimensionValue" flags[Idem];
    PUT "/api/v1/dimensions/{id}" => dm::update_dimension, Perm(F::Objects, A::EDIT), "Sửa giá trị chiều phân tích" req "UpdateDimensionInput" res "DimensionValue";
    PUT "/api/v1/dimensions/{id}/active" => dm::set_dimension_active, Perm(F::Objects, A::EDIT), "Ngừng hoặc dùng lại giá trị chiều" req "ActiveBody" res "OkOut";
    GET "/api/v1/dimensions/{id}/detail" => dx::dim_detail, Perm(F::Objects, A::USE), "Cấp trên, phân loại, ngày bắt đầu và kết thúc của giá trị chiều (DM14, DM15, DM22)" res "DimDetail" flags[ReadsLedger];
    PUT "/api/v1/dimensions/{id}/detail" => dx::set_dim_detail, Perm(F::Objects, A::EDIT), "Đặt cấp trên, phân loại, ngày của giá trị chiều" req "DimDetailInput" res "DimDetail";
    GET "/api/v1/dimensions/{id}/budget" => dx::dim_budget, Perm(F::Objects, A::USE), "Dự toán theo khoản mục chi phí của công trình, đối tượng THCP, hợp đồng (DM15)" res "DimBudget";
    PUT "/api/v1/dimensions/{id}/budget" => dx::set_dim_budget, Perm(F::Objects, A::EDIT), "Lưu dự toán (thay toàn bộ dòng)" req "DimBudgetInput" res "DimBudget";
    GET "/api/v1/dimensions/{id}/budget-report" => dx::dim_budget_report, Perm(F::Reports, A::USE), "Tình hình thực hiện dự toán theo khoản mục (?from=&to=; from trống là từ ngày bắt đầu)" res "BudgetReport" flags[ReadsLedger];
    GET "/api/v1/dimension-details" => dx::list_dim_details, Perm(F::Objects, A::USE), "Cấp trên, phân loại, ngày của mọi giá trị chiều (?kind=)" res_list "DimDetail";
    GET "/api/v1/dimension-categories" => dx::list_dim_categories, Perm(F::Objects, A::USE), "Phân loại giá trị chiều: loại công trình, loại đối tượng THCP, nhóm mã thống kê (?kind=)" res_list "DimCategory";
    POST "/api/v1/dimension-categories" => dx::save_dim_category, Perm(F::Objects, A::EDIT), "Thêm hoặc sửa tên phân loại" req "DimCategory" res "DimCategory" flags[Idem];
    DELETE "/api/v1/dimension-categories/{kind}/{code}" => dx::delete_dim_category, Perm(F::Objects, A::EDIT), "Xóa phân loại chưa dùng" res "OkOut";
    GET "/api/v1/production-orders" => lsx::list_production_orders, Perm(F::Stock, A::USE), "Lệnh sản xuất, kèm chi phí và giá thành đã tập hợp (?status=open|done|cancelled) (KH04)" res_list "ProductionOrder";
    POST "/api/v1/production-orders" => lsx::create_production_order, Perm(F::Stock, A::CREATE), "Lập lệnh sản xuất: tạo đối tượng tập hợp chi phí cùng mã để xuất kho và tính giá thành theo lệnh" req "ProductionOrderInput" res "ProductionOrder" flags[Idem];
    GET "/api/v1/production-orders/{id}" => lsx::production_order, Perm(F::Stock, A::USE), "Một lệnh sản xuất" res "ProductionOrder";
    PUT "/api/v1/production-orders/{id}" => lsx::update_production_order, Perm(F::Stock, A::EDIT), "Sửa lệnh sản xuất đang thực hiện" req "ProductionOrderInput" res "ProductionOrder";
    PUT "/api/v1/production-orders/{id}/status" => lsx::set_production_status, Perm(F::Stock, A::EDIT), "Hoàn thành, hủy hoặc mở lại lệnh sản xuất" req "ProductionStatusInput" res "ProductionOrder";
    GET "/api/v1/opening/wip" => lsx::opening_wip, Perm(F::OpeningBalance, A::USE), "Chi phí dở dang đầu kỳ theo đối tượng THCP, công trình, hợp đồng và đối chiếu với số dư TK dở dang (SD08)" res "OpeningWip" flags[CompanyOnly];
    GET "/api/v1/sale-contracts" => hdg::sale_list, Perm(F::Sale, A::USE), "Hợp đồng bán, tiến độ hóa đơn và thanh toán đến ngày (?as_of=YYYY-MM-DD) (BH03)" res "ContractListView";
    POST "/api/v1/sale-contracts" => hdg::sale_create, Perm(F::Sale, A::CREATE), "Lập hợp đồng bán và các đợt thanh toán" req "ContractInput" res "Contract" flags[Idem];
    GET "/api/v1/sale-contracts/{id}" => hdg::sale_get, Perm(F::Sale, A::USE), "Một hợp đồng bán và các đợt thanh toán (?as_of=YYYY-MM-DD)" res "Contract";
    PUT "/api/v1/sale-contracts/{id}" => hdg::sale_update, Perm(F::Sale, A::EDIT), "Sửa hợp đồng bán, các đợt thanh toán" req "ContractInput" res "Contract";
    PUT "/api/v1/sale-contracts/{id}/status" => hdg::sale_status, Perm(F::Sale, A::EDIT), "Đánh dấu hợp đồng bán đang thực hiện, đã thanh lý hoặc đã hủy" req "ContractStatusInput" res "Contract";
    DELETE "/api/v1/sale-contracts/{id}" => hdg::sale_remove, Perm(F::Sale, A::DELETE), "Xóa thông tin hợp đồng bán (giữ giá trị chiều và chứng từ)" res "OkOut";
    GET "/api/v1/purchase-contracts" => hdg::purchase_list, Perm(F::Purchase, A::USE), "Hợp đồng mua, tiến độ hóa đơn và thanh toán đến ngày (?as_of=YYYY-MM-DD) (MH02)" res "ContractListView";
    POST "/api/v1/purchase-contracts" => hdg::purchase_create, Perm(F::Purchase, A::CREATE), "Lập hợp đồng mua và các đợt thanh toán" req "ContractInput" res "Contract" flags[Idem];
    GET "/api/v1/purchase-contracts/{id}" => hdg::purchase_get, Perm(F::Purchase, A::USE), "Một hợp đồng mua và các đợt thanh toán (?as_of=YYYY-MM-DD)" res "Contract";
    PUT "/api/v1/purchase-contracts/{id}" => hdg::purchase_update, Perm(F::Purchase, A::EDIT), "Sửa hợp đồng mua, các đợt thanh toán" req "ContractInput" res "Contract";
    PUT "/api/v1/purchase-contracts/{id}/status" => hdg::purchase_status, Perm(F::Purchase, A::EDIT), "Đánh dấu hợp đồng mua đang thực hiện, đã thanh lý hoặc đã hủy" req "ContractStatusInput" res "Contract";
    DELETE "/api/v1/purchase-contracts/{id}" => hdg::purchase_remove, Perm(F::Purchase, A::DELETE), "Xóa thông tin hợp đồng mua (giữ giá trị chiều và chứng từ)" res "OkOut";
    GET "/api/v1/loan-contracts" => kuv::list, Perm(F::BankCredit, A::USE), "Khế ước đi vay, cho vay, dư nợ theo khế ước và tách ngắn hạn, dài hạn (?as_of=YYYY-MM-DD) (TG03)" res "LoanTermView";
    POST "/api/v1/loan-contracts" => kuv::create, Perm(F::BankCredit, A::CREATE), "Lập khế ước đi vay hoặc cho vay" req "LoanInput" res "LoanContract" flags[Idem];
    GET "/api/v1/loan-contracts/{id}" => kuv::get, Perm(F::BankCredit, A::USE), "Một khế ước (?as_of=YYYY-MM-DD)" res "LoanContract";
    PUT "/api/v1/loan-contracts/{id}" => kuv::update, Perm(F::BankCredit, A::EDIT), "Sửa khế ước, lịch trả gốc, lãi suất" req "LoanInput" res "LoanContract";
    PUT "/api/v1/loan-contracts/{id}/status" => kuv::status, Perm(F::BankCredit, A::EDIT), "Đánh dấu khế ước đang hiệu lực hoặc đã tất toán" req "LoanStatusInput" res "LoanContract";
    DELETE "/api/v1/loan-contracts/{id}" => kuv::remove, Perm(F::BankCredit, A::DELETE), "Xóa khế ước chưa có lần tính lãi, chứng từ nhận nợ và trả nợ" res "OkOut";
    GET "/api/v1/loan-contracts/{id}/history" => kuv::history, Perm(F::BankCredit, A::USE), "Các lần tính lãi, chứng từ nhận nợ và trả nợ của khế ước" res "LoanHistory";
    POST "/api/v1/loan-contracts/{id}/vouchers" => kuv::create_voucher, Perm(F::BankCredit, A::CREATE), "Lập chứng từ nhận nợ, giải ngân (draw) hoặc trả nợ, thu nợ (settle) từ khế ước" req "LoanVoucherInput" res "LoanVoucherView" flags[Idem];
    POST "/api/v1/loan-vouchers/{id}/cancel" => kuv::cancel_voucher, Perm(F::BankCredit, A::EDIT), "Hủy chứng từ nhận nợ, trả nợ của khế ước" req "LoanCancelInput" res "OkOut" flags[Idem];
    GET "/api/v1/loan-interest/preview" => kuv::interest_preview, Perm(F::BankCredit, A::USE), "Tính thử lãi các khế ước theo dư nợ từng ngày (?from=&to=)" res_list "LoanInterestLine" flags[ReadsLedger];
    POST "/api/v1/loan-interest" => kuv::post_interest, Perm(F::BankCredit, A::CREATE), "Ghi sổ lãi khế ước của kỳ, mỗi khế ước một chứng từ" req "LoanInterestInput" res_list "LoanInterestView" flags[Idem];
    POST "/api/v1/loan-interest/{id}/cancel" => kuv::cancel_interest, Perm(F::BankCredit, A::EDIT), "Hủy lần tính lãi gần nhất của khế ước" req "LoanCancelInput" res "OkOut" flags[Idem];
    GET "/api/v1/cash-forecast" => dbt::view, Perm(F::CashBooks, A::USE), "Dự báo dòng tiền theo tuần hoặc tháng (?as_of=&step=week|month&count=&overdue=1)" res "CashForecast" flags[ReadsLedger];
    GET "/api/v1/cash-plans" => dbt::plans, Perm(F::CashBooks, A::USE), "Khoản thu, chi dự kiến nhập tay" res_list "CashPlanView";
    POST "/api/v1/cash-plans" => dbt::create_plan, Perm(F::GeneralJournal, A::CREATE), "Thêm khoản thu, chi dự kiến" req "CashPlanInput" res "CashPlanView" flags[Idem];
    PUT "/api/v1/cash-plans/{id}" => dbt::update_plan, Perm(F::GeneralJournal, A::CREATE), "Sửa khoản thu, chi dự kiến" req "CashPlanInput" res "CashPlanView";
    DELETE "/api/v1/cash-plans/{id}" => dbt::delete_plan, Perm(F::GeneralJournal, A::CREATE), "Xóa khoản thu, chi dự kiến" res "OkOut";
    GET "/api/v1/fx-issue" => txq::preview, Perm(F::PeriodClosing, A::USE), "Tính tỷ giá xuất quỹ (?from=&to=YYYY-MM-DD): số quy đổi tính lại của các dòng chi ngoại tệ 111, 112 và chênh lệch còn phải điều chỉnh (TM05)" res "FxIssueView" flags[ReadsLedger];
    POST "/api/v1/fx-issue" => txq::post, Perm(F::PeriodClosing, A::CREATE), "Ghi bút toán điều chỉnh tỷ giá xuất quỹ ngày cuối khoảng (Nợ, Có 515, 635)" req "FxIssueRange" res "FxIssueView" flags[Idem];
    GET "/api/v1/fx-issue/sources" => txq::sources, Perm(F::PeriodClosing, A::USE), "Đích danh: các dòng thu ngoại tệ chọn được cho một dòng chi (?line=mã bút toán:số dòng)" res "FxIssueSourceView" flags[ReadsLedger];
    PUT "/api/v1/fx-issue/picks" => txq::picks, Perm(F::PeriodClosing, A::EDIT), "Đích danh: chọn chứng từ gốc và số nguyên tệ lấy từ mỗi chứng từ cho một dòng chi" req "FxPickInput" res "FxIssueSourceView";
    PUT "/api/v1/fx-issue/method" => txq::method, Perm(F::Settings, A::EDIT), "Phương pháp tính tỷ giá xuất quỹ: bình quân gia quyền di động hoặc đích danh" req "FxMethodInput" res "FxMethodView";
    GET "/api/v1/deferred-revenues" => dfr::list, Perm(F::Assets, A::USE), "Bảng phân bổ doanh thu chưa thực hiện (3387), kèm lịch phân bổ từng tháng (BH11)" res_list "DeferredRevenue";
    POST "/api/v1/deferred-revenues" => dfr::create, Perm(F::Assets, A::CREATE), "Lập khoản doanh thu chưa thực hiện cần phân bổ" req "DeferredRevenueInput" res "DeferredRevenue" flags[Idem];
    GET "/api/v1/deferred-revenues/runs" => dfr::runs, Perm(F::Depreciation, A::USE), "Các tháng phân bổ doanh thu đã ghi sổ" res_list "DeferredRunRecord" flags[CompanyOnly];
    POST "/api/v1/deferred-revenues/runs" => dfr::run_post, Perm(F::Depreciation, A::POST), "Ghi sổ phân bổ doanh thu một tháng (ghi bù tháng còn thiếu)" req "AssetRunInput" res "DeferredRunView" flags[Idem, CompanyOnly];
    GET "/api/v1/deferred-revenues/runs/preview" => dfr::run_preview, Perm(F::Depreciation, A::USE), "Xem trước phân bổ doanh thu một tháng (?month=YYYY-MM)" res "DeferredRunView" flags[CompanyOnly];
    POST "/api/v1/deferred-revenues/runs/{month}/cancel" => dfr::run_cancel, Perm(F::Depreciation, A::UNPOST), "Hủy tháng phân bổ doanh thu gần nhất" req "StockCancelInput" res "OkOut" flags[Idem, CompanyOnly];
    GET "/api/v1/deferred-revenues/check" => dfr::check, Perm(F::Assets, A::USE), "Đối chiếu số còn phải phân bổ với số dư TK doanh thu chưa thực hiện (?as_of=YYYY-MM-DD) (SD05)" res_list "DeferredCheck" flags[CompanyOnly];
    GET "/api/v1/deferred-revenues/{id}" => dfr::get, Perm(F::Assets, A::USE), "Một khoản doanh thu chưa thực hiện" res "DeferredRevenue";
    PUT "/api/v1/deferred-revenues/{id}" => dfr::update, Perm(F::Assets, A::EDIT), "Sửa khoản doanh thu chưa thực hiện (đã ghi sổ thì chỉ sửa tên, khách hàng, ghi chú)" req "DeferredRevenueInput" res "DeferredRevenue";
    PUT "/api/v1/deferred-revenues/{id}/status" => dfr::status, Perm(F::Assets, A::EDIT), "Ngừng hoặc tiếp tục phân bổ" req "DeferredStatusInput" res "DeferredRevenue";
    DELETE "/api/v1/deferred-revenues/{id}" => dfr::remove, Perm(F::Assets, A::DELETE), "Xóa khoản chưa ghi sổ phân bổ" res "OkOut";
    PUT "/api/v1/opening/wip" => lsx::set_opening_wip, Perm(F::OpeningBalance, A::EDIT), "Thay toàn bộ chi phí dở dang đầu kỳ theo đối tượng (reason khi xóa hết)" req "OpeningWipSaveInput" res "OpeningWip" flags[CompanyOnly];
    POST "/api/v1/import/objects" => im::import_objects, Perm(F::Objects, A::CREATE), "Nhập đối tượng từ Excel" body File res "ImportedOut" flags[Idem];
    POST "/api/v1/import/opening" => im::import_opening, Perm(F::OpeningBalance, A::CREATE), "Nhập số dư đầu từ Excel (?replace=all|accounts&preview=1&reason=)" body File res "OpeningImportedOut" flags[Idem, CompanyOnly];
    POST "/api/v1/import/einvoice" => im::einvoice_preview, Perm(F::Purchase, A::CREATE), "Đọc hóa đơn điện tử XML đầu vào để điền chứng từ mua hàng (không ghi sổ)" body File res "EInvoicePreview";
    POST "/api/v1/import/vouchers" => im::import_vouchers, Auth, "Nhập chứng từ từ Excel (quyền theo loại chứng từ, ghi sổ ngay)" body File res "VouchersImportedOut" flags[Idem];
    POST "/api/v1/import/bank-statement" => im::import_bank_statement, Perm(F::GeneralJournal, A::CREATE), "Nhập sao kê ngân hàng từ Excel (?account=&currency=)" body File res "BankImportResult" flags[Idem];
    POST "/api/v1/import/assets" => im::import_assets, Perm(F::Assets, A::CREATE), "Nhập thẻ tài sản, CCDC từ Excel" body File res "ImportedOut" flags[Idem];
    POST "/api/v1/import/employees" => im::import_employees, Perm(F::Employees, A::CREATE), "Nhập nhân viên từ Excel" body File res "ImportedOut" flags[Idem];
    POST "/api/v1/import/dependents" => im::import_dependents, Perm(F::Employees, A::EDIT), "Nhập người phụ thuộc từ Excel" body File res "ImportedOut" flags[Idem];
    POST "/api/v1/import/attendance" => im::import_attendance, Perm(F::Attendance, A::EDIT), "Nhập bảng công từ Excel (thay bảng công cùng tháng, cùng người)" body File res "ImportedOut" flags[Idem];
    POST "/api/v1/import/leaves" => im::import_leaves, Perm(F::Attendance, A::EDIT), "Nhập sổ nghỉ dài ngày (thai sản, ốm đau, không lương) từ Excel" body File res "ImportedOut" flags[Idem];
    POST "/api/v1/import/stock-items" => im::import_stock_items, Perm(F::Stock, A::CREATE), "Nhập danh mục mặt hàng kho từ Excel" body File res "ImportedOut" flags[Idem];
    POST "/api/v1/import/stock-opening" => im::import_stock_opening, Perm(F::Stock, A::CREATE), "Nhập tồn kho đầu kỳ từ Excel" body File res "ImportedOut" flags[Idem, CompanyOnly];
    GET "/api/v1/vat-rates" => ex::vat_rates, Auth, "Danh mục thuế suất GTGT còn hiệu lực" res_list "VatRateView";
    GET "/api/v1/reports/vat/invoices" => ex::vat_invoices, Perm(F::TaxReports, A::USE), "Bảng kê hóa đơn đầu vào / đầu ra" res "InvoiceList" flags[WholeCompany, ReadsLedger];
    GET "/api/v1/reports/vat/s61" => ex::vat_s61, Perm(F::TaxReports, A::USE), "Sổ theo dõi thuế GTGT S61-DN" res "S61Book" flags[WholeCompany, ReadsLedger];
    GET "/api/v1/reports/trade/party-month" => ex::trade_party_month, Perm(F::Reports, A::USE), "Doanh thu theo khách hàng (direction=output) hoặc mua hàng theo nhà cung cấp (direction=input), theo tháng" res "PartyMonthSummary" flags[ReadsLedger];
    GET "/api/v1/reports/books/sales" => ex::books_sales, Perm(F::Reports, A::USE), "Sổ chi tiết bán hàng S35-DN (DRAFT)" res "LedgerSetBook" flags[ReadsLedger];
    GET "/api/v1/reports/books/expense" => ex::books_expense, Perm(F::Reports, A::USE), "Sổ chi phí sản xuất, kinh doanh S36-DN (DRAFT; tham số accounts=621,622,… tùy chọn)" res "LedgerSetBook" flags[ReadsLedger];
    GET "/api/v1/reports/books/journal" => ex::books_journal, Perm(F::Reports, A::USE), "Sổ Nhật ký thu tiền, chi tiền, mua hàng, bán hàng S03a1–S03a4-DN (DRAFT; kind=receipts|payments|purchases|sales; kind=cash là S07a-DN)" res "LedgerSetBook" flags[ReadsLedger];
    GET "/api/v1/reports/books/dnsn" => ex::books_dnsn, Perm(F::Reports, A::USE), "Sổ kế toán doanh nghiệp siêu nhỏ theo TT 58/2026 (DRAFT; form=S1-DNSN|S2a-DNSN|S2b-DNSN|S2c-DNSN|S2d-DNSN|S3a-DNSN|S3b-DNSN|S4a-DNSN|S4b-DNSN|S4c-DNSN|S4d-DNSN)" res "LedgerSetBook" flags[ReadsLedger];
    POST "/api/v1/reports/export-table" => ex::export_table, Perm(F::Reports, A::PRINT), "Xuất Excel một bảng báo cáo do giao diện dựng (S10, S31, S32, S37, tồn theo lô, tuổi tồn, công nợ hai chiều, thực hiện đơn hàng, bảng chéo, so sánh kỳ, KQKD theo tháng, Lãi gộp; DRAFT)" req "TableExport";
    GET "/api/v1/reports/management/pnl" => ex::mgmt_pnl, Perm(F::Reports, A::USE), "Kết quả kinh doanh quản trị theo tháng, kiêm Lãi gộp (?from=&to=, tối đa 24 tháng; DRAFT)" res "MonthlyPnl" flags[ReadsLedger];
    GET "/api/v1/reports/management/compare" => ex::mgmt_compare, Perm(F::Reports, A::USE), "So sánh số phát sinh hai kỳ và cơ cấu theo tài khoản (?prefix=&level=&side=&mode=prev|year; DRAFT)" res "Compare" flags[ReadsLedger];
    GET "/api/v1/reports/management/two-way" => ex::mgmt_two_way, Perm(F::DebtReports, A::USE), "Công nợ hai chiều của đối tác vừa là khách hàng vừa là nhà cung cấp (?all=1 liệt kê cả đối tác một chiều; DRAFT)" res "TwoWay" flags[ReadsLedger];
    GET "/api/v1/reports/management/cross" => ex::mgmt_cross, Perm(F::Reports, A::USE), "Bảng chéo hai chiều phân tích (?row=&col=&prefix=&side=; DRAFT)" res "Cross" flags[ReadsLedger];
    GET "/api/v1/reports/vat/summary" => vt::summary, Perm(F::TaxReports, A::USE), "Tổng hợp thuế GTGT theo kỳ" res "VatSummary" flags[WholeCompany, CompanyOnly, ReadsLedger];
    GET "/api/v1/reports/vat/return-01gtgt" => vt::return_01gtgt, Perm(F::TaxReports, A::USE), "Tờ khai 01/GTGT có mã chỉ tiêu và công thức (DRAFT; ô nhập tay qua tham số m<mã>)" res "Gtgt01Form" flags[WholeCompany, CompanyOnly, ReadsLedger];
    POST "/api/v1/vat/offset" => vt::offset, Perm(F::PeriodClosing, A::CREATE), "Kết chuyển thuế GTGT được khấu trừ" req "VatOffsetInput" res "VatOffsetView" flags[Idem, CompanyOnly];
    GET "/api/v1/vat/offsets" => vt::offsets, Perm(F::PeriodClosing, A::USE), "Các lần kết chuyển thuế GTGT" res_list "VatOffsetView" flags[CompanyOnly];
    GET "/api/v1/cit/setting" => ci::get_setting, Perm(F::PeriodClosing, A::USE), "Thuế suất và tài khoản thuế TNDN" res "CitSetting" flags[CompanyOnly];
    PUT "/api/v1/cit/setting" => ci::put_setting, Perm(F::Settings, A::EDIT), "Đặt thuế suất và tài khoản thuế TNDN" req "CitSetting" res "CitSetting" flags[CompanyOnly];
    GET "/api/v1/cit/adjustments" => ci::adjustments, Perm(F::PeriodClosing, A::USE), "Điều chỉnh tính thuế TNDN trong năm" res_list "CitAdjustmentView" flags[CompanyOnly];
    POST "/api/v1/cit/adjustments" => ci::add_adjustment, Perm(F::PeriodClosing, A::CREATE), "Thêm điều chỉnh tính thuế TNDN" req "CitAdjustmentInput" res "CitAdjustmentView" flags[Idem, CompanyOnly];
    DELETE "/api/v1/cit/adjustments/{id}" => ci::delete_adjustment, Perm(F::PeriodClosing, A::EDIT), "Xóa điều chỉnh tính thuế TNDN" res "OkOut" flags[CompanyOnly];
    GET "/api/v1/reports/tax-xml/{kind}" => txx::tax_xml, Perm(F::TaxReports, A::PRINT), "Tệp XML tờ khai gtgt01 (from, to cả tháng hoặc quý) hoặc tndn03 (year, kèm phụ lục 03-1A, 03-2A) để mở bằng HTKK; signer, times (lần khai bổ sung); DRAFT, không nộp" flags[WholeCompany, CompanyOnly, ReadsLedger];
    GET "/api/v1/cit/return-03tndn/appendix-1a" => txx::tndn03_appendix, Perm(F::PeriodClosing, A::USE), "Phụ lục 03-1A/TNDN kết quả sản xuất kinh doanh của năm (year; ô nhập tay pl02, pl07; DRAFT)" res "Pl031a" flags[WholeCompany, CompanyOnly, ReadsLedger];
    GET "/api/v1/cit/return-03tndn" => ci::return_03tndn, Perm(F::PeriodClosing, A::USE), "Tờ khai quyết toán 03/TNDN có mã chỉ tiêu và công thức (DRAFT; ô nhập tay qua tham số m<mã>)" res "Tndn03Form" flags[WholeCompany, CompanyOnly, ReadsLedger];
    GET "/api/v1/tax-overrides" => tret::list_overrides, Perm(F::TaxReturns, A::USE), "Số người lập đã sửa trên tờ khai, bảng kê của một kỳ (kind, from, to)" res "TaxOverrideList" flags[WholeCompany, CompanyOnly];
    POST "/api/v1/tax-overrides" => tret::save_overrides, Perm(F::TaxReturns, A::EDIT), "Sửa số trên tờ khai, bảng kê: đặt, thêm dòng, bỏ dòng, trả về số gốc; không đổi sổ kế toán" req "TaxOverrideSave" res "TaxOverrideList" flags[Idem, WholeCompany, CompanyOnly];
    GET "/api/v1/tax-returns" => tret::list, Perm(F::TaxReturns, A::USE), "Các tờ khai thuế đã lập (nháp, đã nộp); lọc theo kind, from, to, year" res_list "TaxReturnMeta" flags[WholeCompany, CompanyOnly, ReadsLedger];
    POST "/api/v1/tax-returns" => tret::save, Perm(F::TaxReturns, A::CREATE), "Lưu bản nháp tờ khai 01/GTGT hoặc 03/TNDN của một kỳ (có số nhập tay)" req "TaxReturnSave" res "TaxReturnMeta" flags[Idem, WholeCompany, CompanyOnly];
    GET "/api/v1/tax-returns/{id}" => tret::get_one, Perm(F::TaxReturns, A::USE), "Một tờ khai đã lập, ảnh chụp các chỉ tiêu và chỉ tiêu lệch so với số liệu hiện tại" res "TaxReturnDetail" flags[WholeCompany, CompanyOnly, ReadsLedger];
    DELETE "/api/v1/tax-returns/{id}" => tret::remove, Perm(F::TaxReturns, A::EDIT), "Xóa bản nháp tờ khai (bản đã nộp không xóa được)" res "OkOut" flags[WholeCompany, CompanyOnly];
    POST "/api/v1/tax-returns/{id}/file" => tret::file, Perm(F::TaxReturns, A::EDIT), "Đánh dấu bản nháp tờ khai đã nộp (ngày nộp, số tờ khai), chụp lại các chỉ tiêu" req "TaxReturnFile" res "TaxReturnMeta" flags[Idem, WholeCompany, CompanyOnly];
    POST "/api/v1/cit/preview" => ci::preview, Perm(F::PeriodClosing, A::USE), "Tính thử thuế TNDN một kỳ" req "CitRunInput" res "CitRunView" flags[WholeCompany, CompanyOnly, ReadsLedger];
    GET "/api/v1/cit/runs" => ci::runs, Perm(F::PeriodClosing, A::USE), "Các lần tính thuế TNDN trong năm" res_list "CitRunView" flags[CompanyOnly, ReadsLedger];
    POST "/api/v1/cit/runs" => ci::post_run, Perm(F::PeriodClosing, A::CREATE), "Ghi sổ thuế TNDN tạm tính quý hoặc quyết toán năm" req "CitRunInput" res "CitRunView" flags[Idem, CompanyOnly];
    POST "/api/v1/cit/runs/{id}/cancel" => ci::cancel_run, Perm(F::PeriodClosing, A::EDIT), "Hủy lần tính thuế TNDN gần nhất của năm" req "StockCancelInput" res "CitRunView" flags[Idem, CompanyOnly];
    GET "/api/v1/settings/cash-control" => ca::get_control, Perm(F::Settings, A::USE), "Xem kiểm soát quỹ tiền mặt" res "CashControl";
    PUT "/api/v1/settings/cash-control" => ca::put_control, Perm(F::Settings, A::EDIT), "Bật hoặc tắt chặn quỹ tiền mặt âm" req "CashControl" res "CashControl";
    GET "/api/v1/settings/report-signers" => ca::get_signers, Perm(F::Settings, A::USE), "Xem người ký báo cáo (người lập biểu, kế toán trưởng, người đại diện)" res "ReportSigners";
    PUT "/api/v1/settings/report-signers" => ca::put_signers, Perm(F::Settings, A::EDIT), "Đặt người ký báo cáo để in khối chữ ký" req "ReportSigners" res "ReportSigners";
    GET "/api/v1/settings/app/{key}" => aps::get_setting, Perm(F::Settings, A::USE), "Xem một thông số lưu theo dữ liệu kế toán (cấu hình tra cứu Cổng, người ký tờ khai XML)" res "AppSettingView";
    PUT "/api/v1/settings/app/{key}" => aps::put_setting, Perm(F::Settings, A::EDIT), "Đặt một thông số lưu theo dữ liệu kế toán" req "AppSettingInput" res "AppSettingView";
    GET "/api/v1/settings/default-accounts" => aps::get_default_accounts, Perm(F::Trade, A::USE), "Tài khoản ngầm định của chứng từ mua, bán (DM13)" res "AppSettingView";
    GET "/api/v1/settings/vat-period" => aps::get_vat_period, Perm(F::Settings, A::USE), "Kỳ kê khai GTGT đang áp dụng và lịch sử đổi" res "VatPeriodView";
    POST "/api/v1/settings/vat-period" => aps::change_vat_period, Perm(F::Settings, A::EDIT), "Đổi kỳ kê khai GTGT từ một ngày áp dụng (giữ lịch sử)" req "VatPeriodInput" res "VatPeriodView" flags[Idem];
    GET "/api/v1/review-items" => rv::list, Perm(F::Reports, A::USE), "Các điểm cần kế toán trưởng hoặc chuyên gia thuế rà soát và trạng thái ký" res_list "ReviewItem";
    POST "/api/v1/review-items/{code}/sign" => rv::sign, Perm(F::FinancialStatements, A::APPROVE), "Ký một điểm cần rà soát (gửi version đã đọc)" req "ReviewSignInput" res "ReviewItem" flags[Idem];
    POST "/api/v1/review-items/{code}/unsign" => rv::unsign, Perm(F::FinancialStatements, A::APPROVE), "Rút chữ ký một điểm cần rà soát (bắt buộc ghi lý do)" req "ReviewSignInput" res "ReviewItem" flags[Idem];
    GET "/api/v1/bank/reconciliation" => bk::view, Perm(F::CashBooks, A::USE), "Màn đối chiếu ngân hàng: dòng sao kê và dòng sổ của một tài khoản (?account=&currency=&from=&to=)" res "BankRecView" flags[ReadsLedger];
    POST "/api/v1/bank/statements" => bk::import_lines, Perm(F::GeneralJournal, A::CREATE), "Nhập các dòng sao kê ngân hàng" req "BankImportInput" res "BankImportResult" flags[Idem];
    PUT "/api/v1/bank/statement-balance" => bk::set_balance, Perm(F::GeneralJournal, A::CREATE), "Nhập số dư cuối ngày trên sao kê để so với sổ; balance trống là xóa (TI-07)" req "BankStmtBalanceInput" res "OkOut";
    DELETE "/api/v1/bank/statements/{id}" => bk::delete, Perm(F::GeneralJournal, A::CREATE), "Xóa một dòng sao kê chưa khớp" res "OkOut";
    POST "/api/v1/bank/auto-match" => bk::auto_match, Perm(F::GeneralJournal, A::CREATE), "Tự khớp sao kê với sổ cái theo số tiền và ngày" req "BankAutoInput" res "MatchedOut" flags[Idem];
    POST "/api/v1/bank/match" => bk::match_one, Perm(F::GeneralJournal, A::CREATE), "Khớp tay một dòng sao kê với một dòng sổ" req "BankMatchInput" res "OkOut" flags[Idem];
    POST "/api/v1/bank/match-group" => bk::match_group, Perm(F::GeneralJournal, A::CREATE), "Khớp nhiều dòng sao kê với nhiều dòng sổ, tổng hai bên bằng nhau" req "BankGroupInput" res "OkOut" flags[Idem];
    POST "/api/v1/bank/vouchers" => bk::voucher, Perm(F::GeneralJournal, A::CREATE), "Lập, ghi sổ chứng từ thu hoặc chi tiền gửi từ dòng sao kê rồi khớp luôn" req "BankVoucherInput" res "BankVoucherResult" flags[Idem];
    POST "/api/v1/bank/vouchers/batch" => bk::voucher_batch, Perm(F::GeneralJournal, A::CREATE), "Lập loạt chứng từ từ các dòng sao kê theo quy tắc gợi ý" req "BankBatchInput" res "BankBatchResult" flags[Idem];
    GET "/api/v1/bank/rules" => bk::rules, Perm(F::CashBooks, A::USE), "Quy tắc gợi ý hạch toán dòng sao kê" res_list "BankRuleView";
    POST "/api/v1/bank/rules" => bk::create_rule, Perm(F::GeneralJournal, A::CREATE), "Thêm quy tắc gợi ý hạch toán dòng sao kê" req "BankRuleInput" res "BankRuleView" flags[Idem];
    PUT "/api/v1/bank/rules/{id}" => bk::update_rule, Perm(F::GeneralJournal, A::CREATE), "Sửa quy tắc gợi ý hạch toán dòng sao kê" req "BankRuleInput" res "BankRuleView";
    DELETE "/api/v1/bank/rules/{id}" => bk::delete_rule, Perm(F::GeneralJournal, A::CREATE), "Xóa quy tắc gợi ý hạch toán dòng sao kê" res "OkOut";
    POST "/api/v1/bank/unmatch" => bk::unmatch, Perm(F::GeneralJournal, A::CREATE), "Bỏ khớp một dòng sao kê (cả nhóm đã khớp cùng nó)" req "BankUnmatchInput" res "OkOut" flags[Idem];
    POST "/api/v1/prodcost/preview" => pc::preview, Perm(F::PeriodClosing, A::USE), "Tính thử giá thành sản phẩm một tháng" req "ProdCostInput" res "ProdCostView" flags[CompanyOnly, ReadsLedger];
    GET "/api/v1/prodcost/runs" => pc::runs, Perm(F::PeriodClosing, A::USE), "Các lần tính giá thành trong năm" res_list "ProdCostView" flags[CompanyOnly];
    POST "/api/v1/prodcost/runs" => pc::post_run, Perm(F::PeriodClosing, A::CREATE), "Ghi sổ giá thành sản phẩm hoàn thành một tháng" req "ProdCostInput" res "ProdCostView" flags[Idem, CompanyOnly];
    POST "/api/v1/prodcost/runs/{id}/cancel" => pc::cancel_run, Perm(F::PeriodClosing, A::EDIT), "Hủy lần tính giá thành gần nhất" req "StockCancelInput" res "ProdCostView" flags[Idem, CompanyOnly];
    POST "/api/v1/vat/offsets/{id}/cancel" => vt::cancel, Perm(F::PeriodClosing, A::EDIT), "Hủy kết chuyển thuế GTGT gần nhất" req "StockCancelInput" res "OkOut" flags[Idem, CompanyOnly];
    GET "/api/v1/audit" => c::list_audit, Perm(F::AuditLog, A::USE), "Nhật ký kiểm toán" res_list "AuditRow" flags[CompanyOnly, ReadsLedger];
    GET "/api/v1/audit/search" => c::search_audit, Perm(F::AuditLog, A::USE), "Tìm nhật ký trên toàn bộ dữ liệu (?from=&to=YYYY-MM-DD&actor=&q=&kinds=mã,mã&before=&limit=)" res "AuditPage" flags[CompanyOnly, ReadsLedger];
    GET "/api/v1/system/verify" => c::verify, Admin, "Kiểm tra toàn vẹn sổ sách" res "VerifyOut";
    POST "/api/v1/system/backup" => c::backup, Admin, "Sao lưu ngay" body Empty res "BackupOut";
    GET "/api/v1/system/backups" => xh::backups, Admin, "Các bản sao lưu của dữ liệu đang mở, mới nhất trước" res_list "BackupFileOut";
    POST "/api/v1/system/backups/restore-copy" => xh::restore_copy, Admin, "Phục hồi một bản sao lưu thành dữ liệu mới (không ghi đè dữ liệu đang dùng; kiểm tra toàn vẹn trước)" req "RestoreCopyInput" res "RestoreCopyOut";
    GET "/api/v1/system/backup-config" => bkp::get_config, Admin, "Lịch sao lưu tự động của dữ liệu đang mở" res "BackupConfigOut";
    PUT "/api/v1/system/backup-config" => bkp::put_config, Admin, "Đặt lịch sao lưu tự động" req "BackupConfig" res "BackupConfigOut";
    GET "/api/v1/system/backups/{file}/download" => bkp::download, Admin, "Tải một bản sao lưu về máy";
    GET "/api/v1/system/backups/{file}/info" => bkp::info, Admin, "So một bản sao lưu với dữ liệu đang dùng" res "BackupInfoOut";
    POST "/api/v1/system/restore" => bkp::restore_in_place, Admin, "Quay về một bản sao lưu (tự giữ bản hiện tại trước)" req "RestoreInPlaceInput" res "OkOut";
    POST "/api/v1/setup/restore" => bkp::upload, Public, "Mở dữ liệu từ tệp sao lưu tải lên" body File res "UploadRestoreOut";
    POST "/api/v1/setup/restore/{id}" => bkp::choose, Public, "Trùng mã: giữ cả hai hoặc thay dữ liệu đang có" req "UploadChoiceInput" res "UploadRestoreOut";
    POST "/api/v1/system/shutdown" => c::shutdown, Admin, "Sao lưu và thoát" body Empty res "ShutdownOut";
    GET "/api/v1/system/shutdown/plan" => c::stop_plan, Admin, "Ai đang mở VAB và lệnh dừng đã hẹn" res "StopPlanOut";
    POST "/api/v1/system/shutdown/schedule" => c::schedule_stop, Admin, "Hẹn dừng máy chủ, báo trước cho các máy" req "ScheduleStopInput" res "StopPlanOut";
    DELETE "/api/v1/system/shutdown/schedule" => c::cancel_stop, Admin, "Hủy lệnh dừng đã hẹn" res "StopPlanOut";
    GET "/api/v1/payroll/setting" => py::get_setting, Perm(F::Payroll, A::USE), "Cấu hình lương: vùng, tài khoản chi phí" res "PayrollSetting";
    PUT "/api/v1/payroll/setting" => py::put_setting, Perm(F::Payroll, A::EDIT), "Sửa cấu hình lương" req "PayrollSetting" res "PayrollSetting";
    GET "/api/v1/payroll/params" => py::params, Perm(F::Payroll, A::USE), "Các bộ tham số lương, bảo hiểm, thuế TNCN" res_list "ParamSetView";
    POST "/api/v1/payroll/params" => py::add_param, Perm(F::Payroll, A::CREATE), "Thêm bộ tham số có hiệu lực từ một tháng" req "ParamSetInput" res_list "ParamSetView" flags[Idem];
    GET "/api/v1/payroll/employees" => py::employees, Perm(F::Employees, A::USE), "Danh sách nhân viên" res_list "EmployeeView";
    POST "/api/v1/payroll/employees" => py::add_employee, Perm(F::Employees, A::CREATE), "Thêm nhân viên" req "EmployeeEdit" res "EmployeeView" flags[Idem];
    GET "/api/v1/payroll/employees/{id}" => py::get_employee, Perm(F::Employees, A::USE), "Hồ sơ nhân viên và người phụ thuộc" res "EmployeeDetail";
    PUT "/api/v1/payroll/employees/{id}" => py::update_employee, Perm(F::Employees, A::EDIT), "Sửa hồ sơ nhân viên" req "EmployeeEdit" res "EmployeeView";
    DELETE "/api/v1/payroll/employees/{id}" => py::delete_employee, Perm(F::Employees, A::DELETE), "Xóa nhân viên chưa có trên bảng lương" res "OkOut";
    POST "/api/v1/payroll/employees/{id}/dependents" => py::add_dependent, Perm(F::Employees, A::EDIT), "Thêm người phụ thuộc" req "DependentInput" res "EmployeeDetail" flags[Idem];
    PUT "/api/v1/payroll/dependents/{id}" => py::update_dependent, Perm(F::Employees, A::EDIT), "Sửa người phụ thuộc hoặc kết thúc giảm trừ từ một tháng" req "DependentInput" res "EmployeeDetail";
    DELETE "/api/v1/payroll/dependents/{id}" => py::delete_dependent, Perm(F::Employees, A::EDIT), "Xóa người phụ thuộc" res "OkOut";
    GET "/api/v1/payroll/runs" => py::runs, Perm(F::Payroll, A::USE), "Các bảng lương" res_list "PayrollRunRow";
    POST "/api/v1/payroll/runs" => py::create_run, Perm(F::Payroll, A::CREATE), "Lập bảng lương tháng" req "PayrollRunInput" res "PayrollRunView" flags[Idem];
    GET "/api/v1/payroll/runs/{id}" => py::get_run, Perm(F::Payroll, A::USE), "Chi tiết bảng lương" res "PayrollRunView";
    GET "/api/v1/payroll/runs/{id}/export" => py::export_run, Perm(F::Payroll, A::PRINT), "Xuất Excel bảng lương tháng";
    GET "/api/v1/payroll/leaves" => py::leaves, Perm(F::Attendance, A::USE), "Sổ nghỉ dài ngày (thai sản, ốm đau, không lương)" res_list "LeaveView";
    POST "/api/v1/payroll/leaves" => py::add_leave, Perm(F::Attendance, A::EDIT), "Ghi một đợt nghỉ dài ngày" req "LeaveInput" res "LeaveView" flags[Idem];
    DELETE "/api/v1/payroll/leaves/{id}" => py::delete_leave, Perm(F::Attendance, A::EDIT), "Xóa một đợt nghỉ dài ngày" res "OkOut";
    GET "/api/v1/payroll/insurance-changes" => py::insurance_changes, Perm(F::Payroll, A::USE), "Biến động lao động tham gia bảo hiểm của tháng" res "InsuranceChangeView";
    GET "/api/v1/payroll/insurance-changes/export" => py::export_insurance_changes, Perm(F::Payroll, A::PRINT), "Xuất Excel biến động lao động tham gia bảo hiểm";
    DELETE "/api/v1/payroll/runs/{id}" => py::delete_run, Perm(F::Payroll, A::DELETE), "Xóa bảng lương nháp" res "OkOut";
    PUT "/api/v1/payroll/runs/{id}/lines/{employee}" => py::put_line, Perm(F::Payroll, A::EDIT), "Sửa thu nhập một người trên bảng lương nháp" req "PayrollLineEdit" res "PayrollRunView";
    GET "/api/v1/payroll/advances" => py::advances, Perm(F::Payroll, A::USE), "Sổ theo dõi tạm ứng nhân viên (TK 141)" res "AdvanceRegister";
    POST "/api/v1/payroll/advances" => py::give_advance, Perm(F::Payroll, A::POST), "Chi tạm ứng cho nhân viên" req "AdvanceCashInput" res "AdvanceVoucherView" flags[Idem];
    GET "/api/v1/payroll/advances/export" => py::export_advances, Perm(F::Payroll, A::PRINT), "Xuất Excel sổ theo dõi tạm ứng nhân viên";
    GET "/api/v1/payroll/leaves/export" => py::export_leaves, Perm(F::Attendance, A::PRINT), "Xuất Excel sổ nghỉ dài ngày";
    POST "/api/v1/payroll/advances/refund" => py::refund_advance, Perm(F::Payroll, A::POST), "Nhân viên hoàn ứng" req "AdvanceCashInput" res "AdvanceVoucherView" flags[Idem];
    PUT "/api/v1/payroll/runs/{id}/lines/{employee}/deductions" => py::put_deductions, Perm(F::Payroll, A::EDIT), "Sửa khấu trừ khác vào lương một người trên bảng lương nháp" req "PayrollDeductionsEdit" res "PayrollRunView";
    PUT "/api/v1/payroll/runs/{id}/lines/{employee}/insurance" => py::put_insurance, Perm(F::Payroll, A::EDIT), "Kế toán định bảo hiểm tháng này của một người trên bảng lương nháp" req "LineInsuranceEdit" res "PayrollRunView";
    POST "/api/v1/payroll/runs/{id}/recalc" => py::recalc, Perm(F::Payroll, A::EDIT), "Tính lại bảng lương nháp" body Empty res "PayrollRunView" flags[Idem];
    POST "/api/v1/payroll/runs/{id}/apply-attendance" => py::apply_attendance, Perm(F::Payroll, A::EDIT), "Áp dụng bảng công vào bảng lương nháp" body Empty res "PayrollRunView" flags[Idem];
    GET "/api/v1/payroll/attendance" => py::attendance, Perm(F::Attendance, A::USE), "Bảng chấm công của một tháng" res_list "AttendanceView";
    PUT "/api/v1/payroll/attendance" => py::put_attendance, Perm(F::Attendance, A::EDIT), "Lưu bảng công một người trong tháng" req "AttendanceInput" res "AttendanceView";
    DELETE "/api/v1/payroll/attendance/{month}/{employee}" => py::delete_attendance, Perm(F::Attendance, A::EDIT), "Xóa bảng công một người trong tháng" res "OkOut";
    POST "/api/v1/payroll/runs/{id}/post" => py::post_run, Perm(F::Payroll, A::POST), "Ghi sổ bảng lương; thân yêu cầu có thể chọn TK chi phí riêng cho từng nhóm" opt_req "PayrollPostInput" res "PayrollRunView" flags[Idem];
    POST "/api/v1/payroll/runs/{id}/cancel" => py::cancel_run, Perm(F::Payroll, A::UNPOST), "Hủy bảng lương đã ghi sổ" req "StockCancelInput" res "PayrollRunView" flags[Idem];
    POST "/api/v1/payroll/runs/{id}/pay" => py::pay, Perm(F::Payroll, A::POST), "Chi trả lương" req "PayrollPayInput" res "PayrollRunView" flags[Idem];
    POST "/api/v1/payroll/payments/{id}/cancel" => py::cancel_payment, Perm(F::Payroll, A::UNPOST), "Hủy lần chi trả lương" req "StockCancelInput" res "PayrollRunView" flags[Idem];
    GET "/api/v1/payroll/pit-year" => py::pit_year, Perm(F::PitReports, A::USE), "Bảng kê thuế TNCN cả năm" res_list "PitYearRow" flags[WholeCompany, CompanyOnly];
    GET "/api/v1/payroll/insurance-report" => py::insurance_report, Perm(F::Payroll, A::USE), "Bảng kê đóng bảo hiểm của tháng" res "InsuranceReport";
    GET "/api/v1/payroll/pit-return" => py::pit_return, Perm(F::PitReports, A::USE), "Tờ khai khấu trừ thuế TNCN 05/KK-TNCN của một tháng hoặc quý từ bảng lương đã ghi sổ (DRAFT; ô nhập tay qua tham số m<mã>)" res "Kk05Form" flags[WholeCompany, CompanyOnly];
    GET "/api/v1/payroll/pit-qtt" => py::pit_qtt, Perm(F::PitReports, A::USE), "Tờ khai quyết toán thuế TNCN 05/QTT-TNCN của một năm kèm bảng kê 05-1, 05-2, 05-3 từ bảng lương đã ghi sổ (DRAFT; ô nhập tay qua tham số m<mã>)" res "QttForm" flags[WholeCompany, CompanyOnly];
    GET "/api/v1/payroll/pit-authorizations" => py::pit_authorizations, Perm(F::PitReports, A::USE), "Người lao động đã ủy quyền quyết toán thuế TNCN thay trong một năm" res "PitAuthorizationView" flags[WholeCompany, CompanyOnly];
    PUT "/api/v1/payroll/pit-authorizations" => py::set_pit_authorizations, Perm(F::PitReports, A::EDIT), "Đặt hoặc bỏ ủy quyền quyết toán thuế TNCN thay cho một nhóm người lao động" req "PitAuthorizationInput" res "PitAuthorizationView" flags[WholeCompany, CompanyOnly];
    GET "/api/v1/payroll/pit-months" => py::pit_months, Perm(F::PitReports, A::USE), "Số tháng giảm trừ bản thân của từng người trong năm, để xác nhận khi quyết toán thay" res "PitMonthsView" flags[WholeCompany, CompanyOnly];
    PUT "/api/v1/payroll/pit-months" => py::set_pit_months, Perm(F::PitReports, A::EDIT), "Xác nhận số tháng giảm trừ bản thân của một người trong năm" req "PitMonthsInput" res "PitMonthsView" flags[WholeCompany, CompanyOnly];
    GET "/api/v1/payroll/pit-settlement" => py::pit_settlement, Perm(F::PitReports, A::USE), "Quyết toán thuế TNCN năm (so với thuế đã khấu trừ)" res "PitSettlementView" flags[WholeCompany, CompanyOnly];
    GET "/api/v1/recurring" => rc::list, Perm(F::GeneralJournal, A::USE), "Danh sách mẫu chứng từ định kỳ" res_list "RecurringView";
    POST "/api/v1/recurring" => rc::create, Perm(F::GeneralJournal, A::CREATE), "Thêm mẫu chứng từ định kỳ" req "RecurringInput" res "RecurringView" flags[Idem];
    GET "/api/v1/recurring/due" => rc::due, Perm(F::GeneralJournal, A::USE), "Các mẫu chứng từ định kỳ của một tháng" res_list "RecurringDueView";
    POST "/api/v1/recurring/from-voucher" => rc::from_voucher, Perm(F::GeneralJournal, A::CREATE), "Lập mẫu định kỳ từ một chứng từ đã có" req "RecurringFromVoucher" res "RecurringView" flags[Idem];
    POST "/api/v1/recurring/run" => rc::run, Perm(F::GeneralJournal, A::USE), "Tạo chứng từ định kỳ của một tháng" req "RecurringRunInput" res "RecurringRunView" flags[Idem];
    PUT "/api/v1/recurring/{id}" => rc::update, Perm(F::GeneralJournal, A::EDIT), "Sửa mẫu chứng từ định kỳ" req "RecurringInput" res "RecurringView";
    DELETE "/api/v1/recurring/{id}" => rc::remove, Perm(F::GeneralJournal, A::DELETE), "Xóa mẫu chứng từ định kỳ" res "OkOut";
    POST "/api/v1/recurring/{id}/invoice" => rc::add_invoice, Perm(F::GeneralJournal, A::EDIT), "Bổ sung hóa đơn cho chứng từ định kỳ của một tháng đã lập trước khi hóa đơn về" req "RecurringInvoiceInput" res "RecurringRunItem" flags[Idem];
    GET "/api/v1/advances/open" => th::advance_open, Perm(F::GeneralJournal, A::USE), "Tạm ứng còn phải quyết toán đến một ngày, theo nhân viên và từng lần (?as_of=YYYY-MM-DD)" res "AdvanceOpenView";
    GET "/api/v1/advances/settlements" => th::advance_list, Perm(F::GeneralJournal, A::USE), "Các lần quyết toán tạm ứng (?from, ?to tùy chọn)" res_list "AdvanceSettlementView";
    POST "/api/v1/advances/settlements" => th::advance_create, Perm(F::GeneralJournal, A::CREATE), "Quyết toán tạm ứng bằng nhiều hóa đơn, ghi sổ ngay" req "AdvanceSettlementInput" res "AdvanceSettlementView" flags[Idem];
    GET "/api/v1/advances/settlements/{id}" => th::advance_get, Perm(F::GeneralJournal, A::USE), "Một lần quyết toán tạm ứng" res "AdvanceSettlementView";
    PUT "/api/v1/advances/settlements/{id}" => th::advance_update, Perm(F::GeneralJournal, A::EDIT), "Sửa quyết toán tạm ứng (bỏ ghi rồi ghi lại, giữ số)" req "AdvanceSettlementInput" res "AdvanceSettlementView";
    POST "/api/v1/advances/settlements/{id}/cancel" => th::advance_cancel, Perm(F::GeneralJournal, A::USE), "Bỏ quyết toán tạm ứng cùng chứng từ chênh lệch" req "ReasonInput" res "OkOut" flags[Idem];
    POST "/api/v1/advances/settlements/{id}/difference" => th::advance_difference, Perm(F::GeneralJournal, A::CREATE), "Lập chứng từ thu lại hoặc chi thêm phần chênh lệch" req "AdvanceDifferenceInput" res "AdvanceSettlementView" flags[Idem];
    POST "/api/v1/advances/settlements/{id}/difference/cancel" => th::advance_difference_cancel, Perm(F::GeneralJournal, A::USE), "Hủy chứng từ chênh lệch của lần quyết toán" req "ReasonInput" res "AdvanceSettlementView" flags[Idem];
    GET "/api/v1/cost-allocations" => th::alloc_list, Perm(F::GeneralJournal, A::USE), "Các bảng phân bổ chi phí quản trị" res_list "CostAllocView" flags[CompanyOnly];
    POST "/api/v1/cost-allocations" => th::alloc_create, Perm(F::GeneralJournal, A::CREATE), "Lập bảng phân bổ chi phí theo tỷ lệ (không sinh bút toán)" req "CostAllocInput" res "CostAllocView" flags[Idem, CompanyOnly];
    GET "/api/v1/cost-allocations/sources" => th::alloc_sources, Perm(F::GeneralJournal, A::USE), "Chi phí chưa gắn chiều trong kỳ theo tài khoản (?kind, ?from, ?to, ?exclude)" res_list "AllocSource" flags[CompanyOnly];
    GET "/api/v1/cost-allocations/basis" => th::alloc_basis, Perm(F::GeneralJournal, A::USE), "Tỷ lệ tính theo doanh thu hoặc chi phí trực tiếp (?kind, ?from, ?to, ?basis)" res_list "AllocBasisRow" flags[CompanyOnly];
    GET "/api/v1/cost-allocations/report" => th::alloc_report, Perm(F::Reports, A::USE), "Kết quả theo phòng ban, công trình, hợp đồng sau phân bổ (?kind, ?from, ?to)" res "AllocReport" flags[CompanyOnly, ReadsLedger];
    PUT "/api/v1/cost-allocations/{id}" => th::alloc_update, Perm(F::GeneralJournal, A::EDIT), "Sửa hoặc tính lại bảng phân bổ (expected_version)" req "CostAllocUpdateInput" res "CostAllocView" flags[CompanyOnly];
    DELETE "/api/v1/cost-allocations/{id}" => th::alloc_remove, Perm(F::GeneralJournal, A::DELETE), "Xóa bảng phân bổ" res "OkOut" flags[CompanyOnly];
    GET "/api/v1/comparatives" => th::comparative_list, Perm(F::FinancialStatements, A::USE), "Các bộ số liệu so sánh đã nhập" res_list "ComparativeSetInfo" flags[CompanyOnly];
    PUT "/api/v1/comparatives" => th::comparative_save, Perm(F::FinancialStatements, A::CREATE), "Lưu số liệu so sánh của một báo cáo và một kỳ trước ngày mở sổ" req "ComparativeInput" res "ComparativeForm" flags[CompanyOnly];
    GET "/api/v1/comparatives/{statement}" => th::comparative_form, Perm(F::FinancialStatements, A::USE), "Biểu nhập số liệu so sánh (B02, B03, B03G hoặc TK; ?from, ?to)" res "ComparativeForm" flags[CompanyOnly, ReadsLedger];
    GET "/api/v1/retro-adjustments" => th::retro_list, Perm(F::GeneralJournal, A::USE), "Các điều chỉnh hồi tố sai sót năm trước" res_list "RetroView" flags[CompanyOnly];
    POST "/api/v1/retro-adjustments" => th::retro_create, Perm(F::GeneralJournal, A::CREATE), "Điều chỉnh hồi tố: ghi sổ năm nay và trình bày lại số so sánh" req "RetroInput" res "RetroView" flags[Idem, CompanyOnly];
    POST "/api/v1/retro-adjustments/{id}/cancel" => th::retro_cancel, Perm(F::GeneralJournal, A::DELETE), "Bỏ điều chỉnh hồi tố và hủy chứng từ của nó" req "ReasonInput" res "OkOut" flags[Idem, CompanyOnly];
    GET "/api/v1/reports/restatement" => th::restatement, Perm(F::FinancialStatements, A::USE), "Thuyết minh điều chỉnh hồi tố: số đã báo cáo, điều chỉnh, trình bày lại (?from, ?to)" res "RestatementNote" flags[CompanyOnly, ReadsLedger];
    GET "/api/v1/assets" => asx::list, Perm(F::Assets, A::USE), "Danh sách thẻ tài sản" res_list "AssetView";
    POST "/api/v1/assets" => asx::add, Perm(F::Assets, A::CREATE), "Thêm thẻ tài sản, chi phí trả trước" req "NewAssetInput" res "AssetView" flags[Idem];
    GET "/api/v1/assets/runs" => asx::runs, Perm(F::Depreciation, A::USE), "Các tháng khấu hao, phân bổ đã ghi sổ" res_list "AssetRunRecord" flags[CompanyOnly];
    POST "/api/v1/assets/runs" => asx::run_post, Perm(F::Depreciation, A::POST), "Ghi sổ khấu hao, phân bổ một tháng" req "AssetRunInput" res "AssetRunView" flags[Idem, CompanyOnly];
    GET "/api/v1/assets/runs/preview" => asx::run_preview, Perm(F::Depreciation, A::USE), "Xem trước khấu hao, phân bổ một tháng" res "AssetRunView" flags[CompanyOnly];
    POST "/api/v1/assets/runs/{month}/cancel" => asx::run_cancel, Perm(F::Depreciation, A::UNPOST), "Hủy tháng khấu hao, phân bổ gần nhất" req "StockCancelInput" res "OkOut" flags[Idem, CompanyOnly];
    GET "/api/v1/assets/counts" => asx::counts, Perm(F::Assets, A::USE), "Các đợt kiểm kê TSCĐ, CCDC" res_list "AssetCountSummary";
    POST "/api/v1/assets/counts" => asx::count_start, Perm(F::Assets, A::CREATE), "Bắt đầu đợt kiểm kê TSCĐ, CCDC" req "AssetCountInput" res "AssetCountView" flags[Idem];
    GET "/api/v1/assets/counts/{id}" => asx::count_get, Perm(F::Assets, A::USE), "Một đợt kiểm kê TSCĐ, CCDC" res "AssetCountView";
    DELETE "/api/v1/assets/counts/{id}" => asx::count_delete, Perm(F::Assets, A::DELETE), "Xóa đợt kiểm kê chưa đóng" res "OkOut";
    POST "/api/v1/assets/counts/{id}/line" => asx::count_line, Perm(F::Assets, A::EDIT), "Ghi kết quả kiểm kê một thẻ" req "AssetCountLineInput" res "AssetCountView" flags[Idem];
    POST "/api/v1/assets/counts/{id}/extra" => asx::count_extra_add, Perm(F::Assets, A::EDIT), "Ghi tài sản thừa khi kiểm kê" req "AssetCountExtraInput" res "AssetCountView" flags[Idem];
    DELETE "/api/v1/assets/counts/{id}/extra/{extra_id}" => asx::count_extra_remove, Perm(F::Assets, A::EDIT), "Xóa dòng tài sản thừa" res "AssetCountView";
    POST "/api/v1/assets/counts/{id}/close" => asx::count_close, Perm(F::Assets, A::POST), "Đóng đợt kiểm kê" body Empty res "AssetCountView" flags[Idem];
    POST "/api/v1/assets/counts/{id}/reopen" => asx::count_reopen, Perm(F::Assets, A::UNPOST), "Mở lại đợt kiểm kê" body Empty res "AssetCountView" flags[Idem];
    GET "/api/v1/assets/reconciliation" => asx::reconciliation, Perm(F::Assets, A::USE), "Đối chiếu thẻ tài sản với sổ cái" res_list "AssetReconciliationRow" flags[CompanyOnly];
    GET "/api/v1/assets/{id}" => asx::get, Perm(F::Assets, A::USE), "Thẻ tài sản và lịch khấu hao" res "AssetDetail";
    PUT "/api/v1/assets/{id}" => asx::update, Perm(F::Assets, A::EDIT), "Sửa thẻ tài sản, điều chuyển bộ phận" req "AssetUpdateInput" res "AssetView";
    DELETE "/api/v1/assets/{id}" => asx::remove, Perm(F::Assets, A::DELETE), "Xóa thẻ tài sản chưa chạy" res "OkOut";
    POST "/api/v1/assets/{id}/dispose" => asx::dispose, Perm(F::Assets, A::POST), "Thanh lý, xóa sổ tài sản" req "AssetDisposeInput" res "AssetView" flags[Idem];
    POST "/api/v1/assets/{id}/undispose" => asx::undispose, Perm(F::Assets, A::UNPOST), "Hủy thanh lý tài sản" req "StockCancelInput" res "AssetView" flags[Idem];
    POST "/api/v1/assets/{id}/increase" => asx::increase, Perm(F::Assets, A::POST), "Ghi tăng tài sản từ thẻ: Nợ TK nguyên giá / Có TK nguồn" req "AssetIncreaseInput" res "AssetDetail" flags[Idem];
    POST "/api/v1/assets/{id}/increase/cancel" => asx::increase_cancel, Perm(F::Assets, A::UNPOST), "Hủy chứng từ ghi tăng tài sản" req "StockCancelInput" res "AssetDetail" flags[Idem];
    POST "/api/v1/assets/{id}/upgrade" => asx::upgrade, Perm(F::Assets, A::POST), "Nâng cấp tài sản cố định" req "AssetUpgradeInput" res "AssetView" flags[Idem];
    POST "/api/v1/assets/{id}/upgrade/cancel" => asx::upgrade_cancel, Perm(F::Assets, A::UNPOST), "Hủy lần nâng cấp gần nhất của tài sản" req "StockCancelInput" res "AssetView" flags[Idem];
    GET "/api/v1/assets/{id}/output" => asx::output_list, Perm(F::Assets, A::USE), "Sản lượng hàng tháng của thẻ khấu hao theo sản lượng" res_list "AssetOutput";
    PUT "/api/v1/assets/{id}/output" => asx::output_set, Perm(F::Assets, A::EDIT), "Ghi sản lượng một tháng" req "AssetOutputInput" res_list "AssetOutput";
    POST "/api/v1/assets/{id}/revalue" => asx::revalue, Perm(F::Assets, A::POST), "Đánh giá lại tài sản cố định" req "AssetRevalueInput" res "AssetView" flags[Idem];
    POST "/api/v1/assets/{id}/revalue/cancel" => asx::revalue_cancel, Perm(F::Assets, A::UNPOST), "Hủy lần đánh giá lại gần nhất" req "StockCancelInput" res "AssetView" flags[Idem];
    GET "/api/v1/stock/warehouses" => st::list_warehouses, Perm(F::Stock, A::USE), "Danh sách kho" res_list "WarehouseView";
    POST "/api/v1/stock/warehouses" => st::add_warehouse, Perm(F::Stock, A::CREATE), "Thêm kho" req "NewWarehouseInput" res "WarehouseView" flags[Idem];
    PUT "/api/v1/stock/warehouses/{code}/active" => st::set_warehouse_active, Perm(F::Stock, A::EDIT), "Ngừng hoặc dùng lại kho" req "ActiveBody" res "OkOut";
    GET "/api/v1/stock/items" => st::list_items, Perm(F::Stock, A::USE), "Danh sách mặt hàng" res_list "StockItemView";
    POST "/api/v1/stock/items" => st::add_item, Perm(F::Stock, A::CREATE), "Thêm mặt hàng" req "NewStockItemInput" res "StockItemView" flags[Idem];
    PUT "/api/v1/stock/items/{code}/active" => st::set_item_active, Perm(F::Stock, A::EDIT), "Ngừng hoặc dùng lại mặt hàng" req "ActiveBody" res "OkOut";
    PUT "/api/v1/stock/items/{code}" => cx::update_stock_item, Perm(F::Stock, A::EDIT), "Sửa mặt hàng: tên, đơn vị tính, tài khoản kho và giá vốn; phương pháp tính giá chỉ đổi khi chưa có phát sinh" req "UpdateStockItemInput" res "StockItemView";
    PUT "/api/v1/stock/warehouses/{code}" => cx::update_warehouse, Perm(F::Stock, A::EDIT), "Sửa tên kho" req "UpdateWarehouseInput" res "WarehouseView";
    GET "/api/v1/catalog/lists" => cx::list_kinds, Auth, "Các danh mục phụ (đơn vị tính, nhóm hàng, nhóm đối tượng, điều khoản thanh toán, ngân hàng, loại TSCĐ, loại CCDC, phương thức vận chuyển, tổ nhóm nhân viên)" res_list "CatalogKind";
    GET "/api/v1/catalog/lists/{list}" => cx::list_catalog, Auth, "Các dòng của một danh mục phụ" res_list "CatalogListRow";
    POST "/api/v1/catalog/lists/{list}" => cx::add_catalog, Perm(F::Objects, A::CREATE), "Thêm dòng vào danh mục phụ" req "CatalogListInput" res "CatalogListRow" flags[Idem];
    PUT "/api/v1/catalog/lists/{list}/{code}" => cx::update_catalog, Perm(F::Objects, A::EDIT), "Sửa, ngừng hoặc dùng lại dòng của danh mục phụ" req "CatalogListUpdate" res "CatalogListRow";
    DELETE "/api/v1/catalog/lists/{list}/{code}" => cx::delete_catalog, Perm(F::Objects, A::DELETE), "Xóa dòng của danh mục phụ" res "OkOut";
    GET "/api/v1/catalog/ext/{kind}" => cx::list_ext, Auth, "Thông tin thêm của đối tượng, mặt hàng, kho, tài khoản hoặc thẻ tài sản (kind=object|item|warehouse|account|asset)" res_list "ExtRow";
    PUT "/api/v1/catalog/ext/{kind}/{key}" => cx::put_ext, Auth, "Lưu thông tin thêm của một đối tượng, mặt hàng, kho, tài khoản hoặc thẻ tài sản (quyền sửa tương ứng)" req "ExtInput" res "ExtRow";
    GET "/api/v1/company" => cx::get_company, Auth, "Thông tin doanh nghiệp và chế độ kế toán đang dùng" res "CompanyView";
    GET "/api/v1/data-rev" => cx::data_rev, Auth, "Số hiệu thay đổi dữ liệu mới nhất, để giao diện biết có số liệu mới từ máy khác" res "DataRev";
    PUT "/api/v1/company" => cx::update_company, Perm(F::Settings, A::EDIT), "Sửa tên, mã số thuế, địa chỉ và thông tin thêm của doanh nghiệp" req "CompanyInput" res "CompanyView";
    GET "/api/v1/number-rules" => cx::list_number_rules, Perm(F::NumberRules, A::USE), "Danh sách quy tắc đánh số chứng từ, loại chứng từ dùng và số kế tiếp" res_list "NumberRuleView";
    GET "/api/v1/opening/invoices" => cx::list_opening_invoices, Auth, "Công nợ đầu kỳ chi tiết theo hóa đơn" res_list "OpeningInvoiceRow" flags[CompanyOnly];
    PUT "/api/v1/opening/invoices" => cx::save_opening_invoices, Perm(F::OpeningBalance, A::EDIT), "Thay toàn bộ hóa đơn công nợ đầu kỳ của một tài khoản" req "OpeningInvoicesInput" res_list "OpeningInvoiceRow" flags[CompanyOnly];
    POST "/api/v1/objects/{code}/merge" => xh::merge_object, Perm(F::Objects, A::EDIT), "Gộp đối tượng vào một đối tượng khác: chuyển số dư công nợ bằng chứng từ nghiệp vụ khác, ngừng theo dõi mã bị gộp" req "MergeInput" res "MergeView" flags[Idem, CompanyOnly];
    POST "/api/v1/stock/items/{code}/merge" => xh::merge_item, Perm(F::Stock, A::EDIT), "Gộp mặt hàng vào một mặt hàng khác: chuyển số tồn từng kho, ngừng theo dõi mã bị gộp" req "MergeInput" res "MergeView" flags[Idem, CompanyOnly];
    GET "/api/v1/catalog/merges" => xh::list_merges, Auth, "Nhật ký các lần gộp đối tượng, mặt hàng" res_list "MergeView" flags[CompanyOnly];
    POST "/api/v1/stock/opening" => st::opening, Perm(F::Stock, A::CREATE), "Nhập tồn đầu kỳ của kho" req "StockOpeningInput" res "StockMoveView" flags[Idem, CompanyOnly];
    DELETE "/api/v1/stock/opening/{id}" => st::cancel_opening, Perm(F::Stock, A::DELETE), "Hủy dòng tồn kho đầu kỳ (khi kho chưa có phiếu nào khác của mặt hàng)" res "OkOut" flags[CompanyOnly];
    POST "/api/v1/stock/receipts" => st::receipt, Perm(F::Stock, A::CREATE), "Lập phiếu nhập kho (có hạch toán)" req "StockReceiptInput" res "StockMoveView" flags[Idem];
    POST "/api/v1/stock/receipts/{id}/cancel" => st::cancel_receipt, Perm(F::Stock, A::UNPOST), "Hủy phiếu nhập kho (đảo bút toán)" req "StockCancelInput" res "OkOut" flags[Idem];
    POST "/api/v1/stock/issues" => st::issue, Perm(F::Stock, A::CREATE), "Lập phiếu xuất kho (chỉ số lượng)" req "StockIssueInput" res "StockMoveView" flags[Idem];
    DELETE "/api/v1/stock/issues/{id}" => st::cancel_issue, Perm(F::Stock, A::DELETE), "Hủy phiếu xuất kho chưa tính giá vốn" res "OkOut";
    POST "/api/v1/stock/transfers" => st::transfer, Perm(F::Stock, A::CREATE), "Lập phiếu chuyển kho giữa hai kho (chỉ số lượng)" req "StockTransferInput" res "StockTransferView" flags[Idem];
    POST "/api/v1/stock/slips/receipt" => st::receipt_slip, Perm(F::Stock, A::CREATE), "Lập phiếu nhập kho nhiều mặt hàng (một chứng từ, ghi tất cả hoặc không ghi gì)" req "StockReceiptSlipInput" res "StockSlipView" flags[Idem];
    POST "/api/v1/stock/slips/issue" => st::issue_slip, Perm(F::Stock, A::CREATE), "Lập phiếu xuất kho nhiều mặt hàng (ghi tất cả hoặc không ghi gì)" req "StockIssueSlipInput" res "StockSlipView" flags[Idem];
    POST "/api/v1/stock/slips/transfer" => st::transfer_slip, Perm(F::Stock, A::CREATE), "Lập phiếu chuyển kho nhiều mặt hàng (ghi tất cả hoặc không ghi gì)" req "StockTransferSlipInput" res "StockSlipView" flags[Idem];
    DELETE "/api/v1/stock/transfers/{id}" => st::cancel_transfer, Perm(F::Stock, A::DELETE), "Hủy phiếu chuyển kho chưa tính giá vốn" res "OkOut";
    GET "/api/v1/stock/lots" => st::lots, Perm(F::Stock, A::USE), "Xem các lô còn tồn để xuất kho đích danh" res_list "StockLotView";
    POST "/api/v1/stock/stocktakes" => st::stocktake, Perm(F::Stock, A::CREATE), "Lập biên bản kiểm kê kho (thừa/thiếu sinh phiếu nhập/xuất)" req "StocktakeInput" res "StocktakeView" flags[Idem];
    POST "/api/v1/stock/stocktakes/batch" => st::stocktake_batch, Perm(F::Stock, A::CREATE), "Kiểm kê cả kho: nhiều mặt hàng cùng kho, cùng ngày (ghi tất cả hoặc không ghi gì)" req "StocktakeBatchInput" res_list "StocktakeView" flags[Idem];
    GET "/api/v1/stock/stocktakes" => st::stocktakes, Perm(F::Stock, A::USE), "Xem các biên bản kiểm kê kho" res_list "StocktakeView";
    POST "/api/v1/stock/stocktakes/{id}/cancel" => st::cancel_stocktake, Perm(F::Stock, A::DELETE), "Hủy biên bản kiểm kê kho (kèm phiếu sinh ra)" req "StockCancelInput" res "OkOut" flags[Idem];
    GET "/api/v1/stock/costing" => st::costing_preview, Perm(F::StockCosting, A::USE), "Xem trước tính giá vốn đến ngày" res "CostingRun" flags[CompanyOnly];
    POST "/api/v1/stock/costing" => st::costing_post, Perm(F::StockCosting, A::POST), "Tính giá vốn và ghi sổ đến ngày" req "CostingBody" res "CostingRun" flags[Idem, CompanyOnly];
    GET "/api/v1/stock/costing/runs" => st::costing_runs, Perm(F::StockCosting, A::USE), "Các lần tính giá vốn còn hiệu lực" res_list "CostingRunView" flags[CompanyOnly];
    POST "/api/v1/stock/costing/runs/{id}/cancel" => st::cancel_costing, Perm(F::StockCosting, A::UNPOST), "Hủy lần tính giá vốn gần nhất" req "StockCancelInput" res "OkOut" flags[Idem, CompanyOnly];
    GET "/api/v1/stock/card" => st::card, Perm(F::Stock, A::USE), "Thẻ kho của một mặt hàng" res_list "StockCardLine";
    GET "/api/v1/stock/summary" => st::summary, Perm(F::Stock, A::USE), "Bảng nhập xuất tồn" res_list "StockSummaryRow";
    GET "/api/v1/stock/reconciliation" => st::reconciliation, Perm(F::Stock, A::USE), "Đối chiếu sổ kho với sổ cái" res_list "StockReconciliationRow" flags[CompanyOnly];
    GET "/api/v1/stock/reasons" => sd::reasons, Perm(F::Stock, A::USE), "Loại nghiệp vụ nhập, xuất, chuyển kho và tài khoản đối ứng gợi ý" res_list "StockReasonView";
    PUT "/api/v1/stock/reasons/{code}" => sd::set_reason, Perm(F::Stock, A::EDIT), "Sửa tên, tài khoản gợi ý, ngừng dùng một loại nghiệp vụ kho" req "StockReasonInput" res "StockReasonView";
    GET "/api/v1/stock/docs" => sd::docs, Perm(F::Stock, A::USE), "Danh sách phiếu nhập, xuất, chuyển kho trong khoảng ngày, gồm phiếu của mua hàng, bán hàng, kiểm kê, lắp ráp" res_list "StockDocRow";
    GET "/api/v1/stock/issue-sources" => sd::issue_sources, Perm(F::Stock, A::USE), "Dòng nhập của chứng từ mua hàng và phiếu nhập kho có thể lấy hàng để lập phiếu xuất: số nhập, đã xuất, đang nháp, còn lại, kho xuất được, lô, đơn giá nhập (chỉ người có quyền Mua hàng), chiều phân tích" res_list "IssueSourceRow";
    GET "/api/v1/stock/docs/lines" => sd::doc_lines, Perm(F::Stock, A::USE), "Sổ chi tiết nhập, xuất kho theo dòng hàng" res_list "StockDocLineView";
    POST "/api/v1/stock/docs" => sd::doc_create, Perm(F::Stock, A::CREATE), "Lập phiếu kho có số: cất nháp hoặc cất và ghi sổ kho" req "StockDocInput" res "StockDocView" flags[Idem];
    POST "/api/v1/stock/docs/order" => sd::doc_order, Perm(F::Stock, A::EDIT), "Sắp lại thứ tự phiếu kho trong một ngày" req "StockOrderInput" res "OkOut" flags[Idem];
    GET "/api/v1/stock/docs/{id}" => sd::doc, Perm(F::Stock, A::USE), "Xem một phiếu kho theo khóa của danh sách" res "StockDocView";
    PUT "/api/v1/stock/docs/{id}" => sd::doc_update, Perm(F::Stock, A::EDIT), "Sửa phiếu kho (phiếu đã ghi thì bỏ ghi và ghi lại trong một lần, giữ số phiếu)" req "StockDocInput" res "StockDocView";
    POST "/api/v1/stock/docs/{id}/post" => sd::doc_post, Perm(F::Stock, A::CREATE), "Ghi sổ kho phiếu nháp" body Empty res "StockDocView" flags[Idem];
    POST "/api/v1/stock/docs/{id}/unpost" => sd::doc_unpost, Perm(F::Stock, A::UNPOST), "Bỏ ghi phiếu kho về nháp" req "StockDocAction" res "StockDocView" flags[Idem];
    POST "/api/v1/stock/docs/{id}/cancel" => sd::doc_cancel, Perm(F::Stock, A::DELETE), "Hủy phiếu kho" req "StockDocAction" res "OkOut" flags[Idem];
    GET "/api/v1/stock/transits" => ctd::transits, Perm(F::Stock, A::USE), "Hàng đang chuyển kho theo phiếu chuyển đi hai bước (?as_of=&all=1)" res_list "StockTransitView";
    POST "/api/v1/stock/transits/{id}/receive" => ctd::transit_receive, Perm(F::Stock, A::CREATE), "Kho nhận xác nhận hàng đang chuyển: số thực nhận, số thiếu" req "StockTransitReceiveInput" res "StockTransitView" flags[Idem];
    GET "/api/v1/custody/docs" => ctd::docs, Perm(F::Stock, A::USE), "Phiếu nhận, xuất hàng giữ hộ, gia công, bán hộ (?from=&to=)" res_list "CustodyDoc";
    POST "/api/v1/custody/docs" => ctd::create, Perm(F::Stock, A::CREATE), "Lập phiếu nhận hoặc xuất hàng giữ hộ" req "CustodyInput" res "CustodyDoc" flags[Idem];
    GET "/api/v1/custody/docs/{id}" => ctd::doc, Perm(F::Stock, A::USE), "Xem một phiếu hàng giữ hộ" res "CustodyDoc";
    PUT "/api/v1/custody/docs/{id}" => ctd::update, Perm(F::Stock, A::EDIT), "Sửa phiếu hàng giữ hộ" req "CustodyInput" res "CustodyDoc";
    POST "/api/v1/custody/docs/{id}/cancel" => ctd::cancel, Perm(F::Stock, A::DELETE), "Hủy phiếu hàng giữ hộ" req "StockDocAction" res "CustodyDoc" flags[Idem];
    GET "/api/v1/custody/balance" => ctd::balance, Perm(F::Stock, A::USE), "Nhận, xuất, còn giữ theo chủ hàng và mặt hàng (?from=&to=)" res_list "CustodyBalance";
    GET "/api/v1/custody/entries" => ctd::entries, Perm(F::Stock, A::USE), "Sổ chi tiết hàng giữ hộ (?from=&to=)" res_list "CustodyEntry";
    GET "/api/v1/stock/on-hand" => sd::on_hand, Perm(F::Stock, A::USE), "Tồn và số xuất được của từng mặt hàng tại một ngày" res_list "StockOnHandRow";
    GET "/api/v1/stock/costing/lines" => sd::costing_lines, Perm(F::StockCosting, A::USE), "Xem trước tính giá xuất theo từng dòng phiếu" res_list "CostingLine" flags[CompanyOnly];
    POST "/api/v1/stock/costing/items" => sd::costing_items, Perm(F::StockCosting, A::POST), "Tính giá xuất và ghi sổ cho các mặt hàng chọn" req "CostingItemsBody" res "CostingRun" flags[Idem, CompanyOnly];
    POST "/api/v1/stock/costing/redo" => sd::costing_redo, Perm(F::StockCosting, A::UNPOST), "Bỏ tính giá hoặc tính lại giá xuất từ một ngày (có xem trước)" req "CostingRedoInput" res "CostingRedoView" flags[Idem, CompanyOnly];
    GET "/api/v1/stock/aging" => sd::aging, Perm(F::Stock, A::USE), "Tuổi tồn kho, hàng chậm luân chuyển" res_list "StockAgingRow";
    GET "/api/v1/stock/lot-balance" => sd::lot_balance, Perm(F::Stock, A::USE), "Tồn theo số lô, hạn dùng" res_list "StockLotBalance";
    GET "/api/v1/stock/counts" => sd::counts, Perm(F::Stock, A::USE), "Các biên bản kiểm kê kho" res_list "StockCountView";
    POST "/api/v1/stock/counts" => sd::count_create, Perm(F::Stock, A::CREATE), "Lập biên bản kiểm kê kho (nháp)" req "StockCountInput" res "StockCountView" flags[Idem];
    GET "/api/v1/stock/counts/sheet" => sd::count_sheet, Perm(F::Stock, A::USE), "Số tồn sổ sách của kho tại ngày kiểm kê" res_list "StockCountLineView";
    GET "/api/v1/stock/counts/{id}" => sd::count, Perm(F::Stock, A::USE), "Xem một biên bản kiểm kê kho" res "StockCountView";
    PUT "/api/v1/stock/counts/{id}" => sd::count_update, Perm(F::Stock, A::EDIT), "Sửa biên bản kiểm kê kho chưa xử lý" req "StockCountInput" res "StockCountView";
    POST "/api/v1/stock/counts/{id}/process" => sd::count_process, Perm(F::Stock, A::POST), "Xử lý chênh lệch kiểm kê vào sổ kho (1381, 3381)" body Empty res "StockCountView" flags[Idem];
    POST "/api/v1/stock/counts/{id}/reopen" => sd::count_reopen, Perm(F::Stock, A::UNPOST), "Mở lại biên bản kiểm kê, hủy phiếu thừa thiếu đã sinh" req "StockDocAction" res "StockCountView" flags[Idem];
    POST "/api/v1/stock/counts/{id}/cancel" => sd::count_cancel, Perm(F::Stock, A::DELETE), "Hủy biên bản kiểm kê chưa xử lý" req "StockDocAction" res "OkOut" flags[Idem];
    POST "/api/v1/stock/counts/{id}/resolutions" => sd::count_resolve, Perm(F::Stock, A::POST), "Ghi quyết định xử lý tài sản thiếu, thừa của biên bản kiểm kê" req "CountResolutionInput" res "StockCountView" flags[Idem];
    POST "/api/v1/stock/counts/{id}/resolutions/{rid}/cancel" => sd::count_unresolve, Perm(F::Stock, A::UNPOST), "Hủy quyết định xử lý chênh lệch kiểm kê" req "StockDocAction" res "StockCountView" flags[Idem];
    GET "/api/v1/stock/provisions" => sd::provisions, Perm(F::Stock, A::USE), "Các lần lập dự phòng giảm giá hàng tồn kho" res_list "ProvisionView" flags[CompanyOnly];
    GET "/api/v1/stock/provisions/sheet" => sd::provision_sheet, Perm(F::Stock, A::USE), "Bảng tính dự phòng giảm giá hàng tồn kho đến một ngày" res "ProvisionView" flags[CompanyOnly];
    POST "/api/v1/stock/provisions" => sd::provision_post, Perm(F::Stock, A::POST), "Trích lập hoặc hoàn nhập dự phòng giảm giá hàng tồn kho" req "ProvisionInput" res "ProvisionView" flags[Idem, CompanyOnly];
    POST "/api/v1/stock/provisions/{id}/cancel" => sd::provision_cancel, Perm(F::Stock, A::UNPOST), "Hủy lần lập dự phòng gần nhất" req "StockDocAction" res "OkOut" flags[Idem, CompanyOnly];
    GET "/api/v1/stock/norms" => sd::norms, Perm(F::Stock, A::USE), "Định mức nguyên vật liệu của thành phẩm" res_list "NormView";
    PUT "/api/v1/stock/norms/{code}" => sd::set_norm, Perm(F::Stock, A::EDIT), "Khai định mức nguyên vật liệu của một thành phẩm" req "NormInput" res "NormView";
    GET "/api/v1/reports/partner-balances" => pa::balances, Perm(F::DebtReports, A::USE), "Tổng hợp công nợ theo đối tượng; group_by = order | contract | project | buyer tách theo đơn hàng, hợp đồng, công trình, nhân viên (MUA-10)" res "PartnerBalances" flags[ReadsLedger];
    GET "/api/v1/reports/partner-aging" => pa::aging, Perm(F::DebtReports, A::USE), "Tuổi nợ phải thu, phải trả" res "PartnerAging" flags[ReadsLedger];
    GET "/api/v1/partners/open-docs" => pa::open_docs, Perm(F::DebtReports, A::USE), "Chứng từ công nợ của một đối tượng (account, object, as_of) với số đã đối trừ, số còn lại" res "DebtDocs" flags[ReadsLedger];
    GET "/api/v1/partners/offsets" => pa::offsets, Perm(F::DebtReports, A::USE), "Các dòng đối trừ chứng từ công nợ đã lưu" res_list "DebtOffsetRow";
    POST "/api/v1/partners/offsets" => pa::save_offsets, Perm(F::Trade, A::CREATE), "Đối trừ chứng từ công nợ: các cặp chọn, hoặc auto cũ trước; không ghi sổ" req "DebtOffsetInput" res_list "DebtOffsetRow" flags[Idem];
    DELETE "/api/v1/partners/offsets/{id}" => pa::delete_offset, Perm(F::Trade, A::DELETE), "Bỏ đối trừ một dòng" res "OkOut";
    POST "/api/v1/partners/settlements" => pa::settle, Perm(F::Trade, A::CREATE), "Thu, trả tiền theo hóa đơn: cất, ghi sổ phiếu và đối trừ trong một giao dịch" req "SettlementInput" res "SettlementView" flags[Idem];
    POST "/api/v1/trade/sales" => tr::post_sale, Perm(F::Sale, A::CREATE), "Lập chứng từ bán hàng (doanh thu, VAT, công nợ, xuất kho)" req "TradeInput" res "TradeView" flags[Idem];
    POST "/api/v1/trade/purchases" => tr::post_purchase, Perm(F::Purchase, A::CREATE), "Lập chứng từ mua hàng (hàng, VAT đầu vào, công nợ, nhập kho)" req "TradeInput" res "TradeView" flags[Idem];
    GET "/api/v1/trade/documents/grid" => lst::trade_grid, Perm(F::Trade, A::USE), "Danh sách chứng từ mua hoặc bán lọc, sắp, cộng ở lõi" res "GridPage";
    GET "/api/v1/trade/documents" => tr::list, Perm(F::Trade, A::USE), "Danh sách chứng từ mua bán" res_list "TradeView";
    GET "/api/v1/trade/documents/{id}" => tr::get, Perm(F::Trade, A::USE), "Xem một chứng từ mua bán" res "TradeView";
    PUT "/api/v1/trade/documents/{id}" => tr::update, Perm(F::Trade, A::EDIT), "Sửa chứng từ mua bán đã ghi sổ (bỏ ghi, ghi lại theo nội dung mới, giữ số chứng từ)" req "TradeInput" res "TradeView";
    GET "/api/v1/trade/documents/{id}/copy" => tr::copy, Perm(F::Trade, A::USE), "Nội dung cho form sao chép chứng từ mua bán (ngày hôm nay, số hóa đơn trống; cần quyền Thêm mua hoặc bán)" res "TradeCopy";
    GET "/api/v1/trade/documents/{id}/input" => tr::input, Perm(F::Trade, A::USE), "Nội dung đã nhập của chứng từ mua bán, để sửa" res "TradeInput";
    POST "/api/v1/trade/documents/{id}/seen" => tr::seen, Perm(F::Trade, A::EDIT), "Đánh dấu đã xem các ô VAB điền của chứng từ mua, không ghi lại phiếu (26/12/2026)" req "SeenInput" res "TradeInput" flags[Idem];
    GET "/api/v1/trade/documents/{id}/due" => xh::voucher_due, Perm(F::Trade, A::USE), "Hạn thanh toán của chứng từ mua bán (DM21)" res "VoucherDueView";
    PUT "/api/v1/trade/documents/{id}/due" => xh::save_voucher_due, Perm(F::Trade, A::EDIT), "Đặt hạn thanh toán riêng cho chứng từ mua bán; để trống thì theo điều khoản của đối tượng" req "VoucherDueInput" res "VoucherDueView";
    POST "/api/v1/trade/documents/{id}/unpost" => tr::unpost, Perm(F::Trade, A::UNPOST), "Bỏ ghi chứng từ mua bán: ra khỏi sổ, báo cáo, bỏ phiếu kho; ở lại danh sách giữ số, sửa và ghi lại được" req "StockCancelInput" res "TradeView" flags[Idem];
    POST "/api/v1/trade/documents/{id}/post" => tr::repost, Perm(F::Trade, A::EDIT), "Ghi lại chứng từ mua bán đang bỏ ghi theo nội dung đã nhập, giữ số" body Empty res "TradeView" flags[Idem];
    POST "/api/v1/trade/documents/{id}/cancel" => tr::cancel, Perm(F::Trade, A::UNPOST), "Hủy chứng từ mua bán (đảo bút toán, bỏ phiếu kho)" req "StockCancelInput" res "OkOut" flags[Idem];
    GET "/api/v1/assemblies" => asm::list, Perm(F::Stock, A::USE), "Phiếu lắp ráp, tháo dỡ (?kind=&status=&from=&to=)" res_list "AssemblyView";
    POST "/api/v1/assemblies" => asm::add, Perm(F::Stock, A::CREATE), "Lập phiếu lắp ráp hoặc tháo dỡ (xuất kho linh kiện, chưa nhập thành phẩm)" req "AssemblyInput" res "AssemblyView" flags[Idem];
    GET "/api/v1/assemblies/{id}" => asm::get, Perm(F::Stock, A::USE), "Xem một phiếu lắp ráp/tháo dỡ" res "AssemblyView";
    POST "/api/v1/assemblies/{id}/complete" => asm::complete, Perm(F::Stock, A::POST), "Hoàn tất: nhập kho thành phẩm theo giá vốn linh kiện (đã tính giá vốn) cộng chi phí thêm" req "AssemblyCompleteInput" res "AssemblyView" flags[Idem];
    POST "/api/v1/assemblies/{id}/reopen" => asm::reopen, Perm(F::Stock, A::UNPOST), "Hủy hoàn tất (đảo chứng từ, xóa phiếu nhập thành phẩm)" req "StockCancelInput" res "AssemblyView" flags[Idem];
    POST "/api/v1/assemblies/{id}/cancel" => asm::cancel, Perm(F::Stock, A::DELETE), "Hủy phiếu đang mở (linh kiện chưa tính giá vốn)" req "StockCancelInput" res "AssemblyView" flags[Idem];
    GET "/api/v1/overhead/sources" => gtc::overhead_sources, Perm(F::PeriodClosing, A::USE), "Chi phí chung chưa phân bổ của kỳ (?from=&to=)" res_list "OverheadSource" flags[CompanyOnly];
    POST "/api/v1/overhead/preview" => gtc::overhead_preview, Perm(F::PeriodClosing, A::USE), "Tính thử phân bổ chi phí chung cho các đối tượng" req "OverheadInput" res "OverheadView" flags[CompanyOnly, ReadsLedger];
    GET "/api/v1/overhead/runs" => gtc::overhead_runs, Perm(F::PeriodClosing, A::USE), "Các lần phân bổ chi phí chung trong năm (?year=)" res_list "OverheadView" flags[CompanyOnly];
    POST "/api/v1/overhead/runs" => gtc::overhead_post, Perm(F::PeriodClosing, A::CREATE), "Ghi sổ phân bổ chi phí chung" req "OverheadInput" res "OverheadView" flags[Idem, CompanyOnly];
    POST "/api/v1/overhead/runs/{id}/cancel" => gtc::overhead_cancel, Perm(F::PeriodClosing, A::EDIT), "Hủy lần phân bổ chi phí chung" req "StockCancelInput" res "OverheadView" flags[Idem, CompanyOnly];
    GET "/api/v1/stagecost/routes" => gtc::routes, Perm(F::PeriodClosing, A::USE), "Quy trình sản xuất nhiều công đoạn" res_list "StageRouteView" flags[CompanyOnly];
    POST "/api/v1/stagecost/routes" => gtc::create_route, Perm(F::PeriodClosing, A::CREATE), "Lập quy trình sản xuất nhiều công đoạn" req "StageRouteInput" res "StageRouteView" flags[Idem, CompanyOnly];
    PUT "/api/v1/stagecost/routes/{id}" => gtc::update_route, Perm(F::PeriodClosing, A::EDIT), "Sửa quy trình sản xuất" req "StageRouteInput" res "StageRouteView" flags[CompanyOnly];
    DELETE "/api/v1/stagecost/routes/{id}" => gtc::delete_route, Perm(F::PeriodClosing, A::EDIT), "Xóa quy trình chưa tính giá thành" res "OkOut" flags[CompanyOnly];
    GET "/api/v1/stagecost/runs" => gtc::runs, Perm(F::PeriodClosing, A::USE), "Các lần tính giá thành của một quy trình (?route=)" res_list "StageRunView" flags[CompanyOnly];
    POST "/api/v1/stagecost/preview" => gtc::preview, Perm(F::PeriodClosing, A::USE), "Tính thử giá thành nhiều công đoạn của một tháng" req "StageRunInput" res "StageRunView" flags[CompanyOnly, ReadsLedger];
    POST "/api/v1/stagecost/runs" => gtc::post_run, Perm(F::PeriodClosing, A::CREATE), "Ghi sổ giá thành nhiều công đoạn, nhập kho bán thành phẩm và thành phẩm" req "StageRunInput" res "StageRunView" flags[Idem, CompanyOnly];
    POST "/api/v1/stagecost/runs/{id}/cancel" => gtc::cancel_run, Perm(F::PeriodClosing, A::EDIT), "Hủy lần tính giá thành gần nhất của quy trình" req "StockCancelInput" res "StageRunView" flags[Idem, CompanyOnly];
    GET "/api/v1/jobcost/summary" => jc::summary, Perm(F::Reports, A::USE), "Giá thành theo công trình/vụ việc hoặc hợp đồng/đơn hàng (?kind=&to=)" res "JobCostSummary" flags[CompanyOnly, ReadsLedger];
    POST "/api/v1/jobcost/preview" => jc::preview, Perm(F::PeriodClosing, A::USE), "Tính thử giá thành một đối tượng" req "JobCostInput" res "JobCostView" flags[CompanyOnly, ReadsLedger];
    GET "/api/v1/jobcost/runs" => jc::runs, Perm(F::PeriodClosing, A::USE), "Các lần tính giá thành theo đối tượng (?kind=&code=)" res_list "JobCostView" flags[CompanyOnly];
    POST "/api/v1/jobcost/runs" => jc::post_run, Perm(F::PeriodClosing, A::CREATE), "Ghi sổ giá thành một đối tượng" req "JobCostInput" res "JobCostView" flags[Idem, CompanyOnly];
    POST "/api/v1/jobcost/runs/{id}/cancel" => jc::cancel_run, Perm(F::PeriodClosing, A::EDIT), "Hủy lần tính giá thành gần nhất của đối tượng" req "StockCancelInput" res "JobCostView" flags[Idem, CompanyOnly];
    GET "/api/v1/orders/profit" => od::order_profit, Perm(F::Trade, A::USE), "Lãi lỗ theo đơn bán hàng: doanh thu, giá vốn của chứng từ gắn vào đơn (?from=&to=)" res_list "OrderProfitRow";
    GET "/api/v1/orders" => od::list_orders, Perm(F::Trade, A::USE), "Báo giá, đơn bán, đơn mua (?kind=&status=&from=&to=)" res_list "OrderView";
    POST "/api/v1/orders" => od::add_order, Perm(F::Trade, A::CREATE), "Lập báo giá, đơn bán hoặc đơn mua (nháp, không ghi sổ)" req "OrderInput" res "OrderView" flags[Idem];
    GET "/api/v1/orders/{id}" => od::get_order, Perm(F::Trade, A::USE), "Xem một báo giá/đơn hàng kèm mức thực hiện" res "OrderView";
    PUT "/api/v1/orders/{id}" => od::update_order, Perm(F::Trade, A::EDIT), "Sửa báo giá/đơn hàng nháp (expected_version)" req "OrderUpdateInput" res "OrderView";
    DELETE "/api/v1/orders/{id}" => od::delete_order, Perm(F::Trade, A::DELETE), "Xóa báo giá/đơn hàng nháp" res "OkOut";
    POST "/api/v1/orders/{id}/confirm" => od::confirm_order, Perm(F::Trade, A::EDIT), "Chốt báo giá/đơn hàng" body Empty res "OrderView" flags[Idem];
    POST "/api/v1/orders/{id}/close" => od::close_order, Perm(F::Trade, A::EDIT), "Đóng báo giá/đơn hàng đã chốt (kết thúc theo dõi)" body Empty res "OrderView" flags[Idem];
    POST "/api/v1/orders/{id}/cancel" => od::cancel_order, Perm(F::Trade, A::EDIT), "Hủy báo giá/đơn hàng (cần lý do; không còn chứng từ hiệu lực)" req "OrderCancelInput" res "OrderView" flags[Idem];
    POST "/api/v1/orders/{id}/convert" => od::convert_quote, Perm(F::Trade, A::CREATE), "Lập đơn bán nháp từ báo giá đã chốt" body Empty res "OrderView" flags[Idem];
    POST "/api/v1/orders/{id}/documents" => od::link_document, Perm(F::Trade, A::EDIT), "Gắn chứng từ bán/mua vào đơn" req "OrderLinkInput" res "OrderView" flags[Idem];
    DELETE "/api/v1/orders/{id}/documents/{voucher_id}" => od::unlink_document, Perm(F::Trade, A::EDIT), "Gỡ chứng từ khỏi đơn" res "OrderView";
    POST "/api/v1/trade/offset" => tr::offset, Perm(F::Trade, A::CREATE), "Bù trừ công nợ phải thu với phải trả" req "OffsetInput" res "VoucherView" flags[Idem];
    POST "/api/v1/trade/adjustments" => tr::post_adjust, Perm(F::Trade, A::CREATE), "Lập chứng từ trả lại/giảm giá hàng bán hoặc hàng mua" req "AdjustInput" res "AdjustView" flags[Idem];
    GET "/api/v1/trade/adjustments" => tr::list_adjusts, Perm(F::Trade, A::USE), "Danh sách chứng từ trả lại/giảm giá" res_list "AdjustView";
    GET "/api/v1/trade/adjustments/{id}" => tr::get_adjust, Perm(F::Trade, A::USE), "Xem một chứng từ trả lại/giảm giá" res "AdjustView";
    POST "/api/v1/trade/adjustments/{id}/cancel" => tr::cancel_adjust, Perm(F::Trade, A::UNPOST), "Hủy chứng từ trả lại/giảm giá" req "StockCancelInput" res "OkOut" flags[Idem];
    GET "/api/v1/trade/invoice-receipts/candidates" => tr::invoice_candidates, Perm(F::Trade, A::USE), "Chứng từ mua không kèm hóa đơn, chưa nhận hóa đơn (partner, from, to), kèm dòng hàng (MUA-01)" res_list "InvoiceCandidate";
    POST "/api/v1/trade/invoice-receipts" => tr::post_invoice_receipt, Perm(F::Purchase, A::CREATE), "Nhận hóa đơn mua hàng cho chứng từ mua đã lập: thuế GTGT vào kỳ của ngày nhận (MUA-01)" req "InvoiceReceiptInput" res "InvoiceReceiptView" flags[Idem];
    GET "/api/v1/trade/invoice-receipts" => tr::list_invoice_receipts, Perm(F::Trade, A::USE), "Danh sách chứng từ nhận hóa đơn (from, to, partner)" res_list "InvoiceReceiptView";
    GET "/api/v1/trade/invoice-receipts/{id}" => tr::get_invoice_receipt, Perm(F::Trade, A::USE), "Xem một chứng từ nhận hóa đơn" res "InvoiceReceiptView";
    POST "/api/v1/trade/invoice-receipts/{id}/cancel" => tr::cancel_invoice_receipt, Perm(F::Trade, A::UNPOST), "Hủy chứng từ nhận hóa đơn (đảo bút toán; chứng từ gốc trở lại chưa có hóa đơn)" req "StockCancelInput" res "OkOut" flags[Idem];
    GET "/api/v1/trade/transit-open" => tr::transit_open, Perm(F::Trade, A::USE), "Hàng mua đang đi đường (TK 151) còn chưa về đến ngày as_of (partner) (MUA-02)" res_list "TransitOpenRow";
    POST "/api/v1/trade/transit-arrivals" => tr::post_transit_arrival, Perm(F::Purchase, A::CREATE), "Nhập kho hàng mua đi đường: Nợ TK kho / Có 151 (MUA-02)" req "TransitArrivalInput" res "TransitArrivalView" flags[Idem];
    GET "/api/v1/trade/transit-arrivals" => tr::list_transit_arrivals, Perm(F::Trade, A::USE), "Danh sách chứng từ nhập kho hàng đi đường (from, to)" res_list "TransitArrivalView";
    GET "/api/v1/trade/transit-arrivals/{id}" => tr::get_transit_arrival, Perm(F::Trade, A::USE), "Xem một chứng từ nhập kho hàng đi đường" res "TransitArrivalView";
    POST "/api/v1/trade/transit-arrivals/{id}/cancel" => tr::cancel_transit_arrival, Perm(F::Trade, A::UNPOST), "Hủy nhập kho hàng đi đường (lần về sau cùng của mỗi lô, hàng về chưa xuất)" req "StockCancelInput" res "OkOut" flags[Idem];
    POST "/api/v1/trade/purchase-costs/preview" => tr::preview_purchase_cost, Perm(F::Purchase, A::CREATE), "Xem trước bảng phân bổ chi phí mua hàng, không ghi (MUA-03)" req "PurchaseCostInput" res "PurchaseCostView";
    POST "/api/v1/trade/purchase-costs" => tr::post_purchase_cost, Perm(F::Purchase, A::CREATE), "Chứng từ chi phí mua hàng phân bổ cho một hay nhiều chứng từ mua (MUA-03)" req "PurchaseCostInput" res "PurchaseCostView" flags[Idem];
    GET "/api/v1/trade/purchase-costs" => tr::list_purchase_costs, Perm(F::Trade, A::USE), "Danh sách chứng từ chi phí mua hàng (from, to)" res_list "PurchaseCostView";
    GET "/api/v1/trade/purchase-costs/{id}" => tr::get_purchase_cost, Perm(F::Trade, A::USE), "Xem chứng từ chi phí mua hàng kèm bảng phân bổ" res "PurchaseCostView";
    POST "/api/v1/trade/purchase-costs/{id}/cancel" => tr::cancel_purchase_cost, Perm(F::Trade, A::UNPOST), "Hủy chứng từ chi phí mua hàng (đảo bút toán, bỏ phiếu điều chỉnh giá trị kho)" req "StockCancelInput" res "OkOut" flags[Idem];
    GET "/api/v1/reports/purchase/detail" => tr::report_purchase_detail, Perm(F::Reports, A::USE), "Sổ chi tiết mua hàng (from, to, partner, item, buyer) (MUA-07)" res_list "PurchaseDetailRow" flags[ReadsLedger];
    GET "/api/v1/reports/purchase/by-buyer" => tr::report_purchase_by_buyer, Perm(F::Reports, A::USE), "Tổng hợp mua hàng theo nhân viên mua hàng và mặt hàng (from, to, buyer) (MUA-07)" res_list "PurchaseByBuyerRow" flags[ReadsLedger];
    GET "/api/v1/reports/purchase/payable-invoices" => tr::report_payable_invoices, Perm(F::Reports, A::USE), "Chi tiết công nợ phải trả theo hóa đơn (as_of, partner) (MUA-07)" res_list "PayableInvoiceRow" flags[ReadsLedger];
    GET "/api/v1/reports/purchase/order-progress" => tr::report_order_progress, Perm(F::Reports, A::USE), "Tình hình thực hiện đơn mua hàng (from, to, partner) (MUA-07)" res_list "OrderProgressRow" flags[ReadsLedger];
    GET "/api/v1/reports/purchase/transit" => tr::report_transit, Perm(F::Reports, A::USE), "Hàng mua đang đi đường đến ngày (as_of, partner) (MUA-07)" res_list "TransitOpenRow" flags[ReadsLedger];
    GET "/api/v1/reports/purchase/cost-reconciliation" => tr::report_purchase_cost_recon, Perm(F::Reports, A::USE), "Đối chiếu chi phí mua hàng: chứng từ chi phí đã phân bổ hết, chi phí của từng chứng từ mua (from, to) (MUA-07)" res_list "PurchaseCostReconRow" flags[ReadsLedger];
    POST "/api/v1/gdt/captcha" => gd::captcha, Perm(F::Trade, A::CREATE), "Lấy ảnh CAPTCHA để đăng nhập Cổng hóa đơn điện tử" body Empty;
    POST "/api/v1/gdt/login" => gd::login, Perm(F::Trade, A::CREATE), "Đăng nhập Cổng hóa đơn điện tử bằng tài khoản nhập tay, hoặc saved: true để dùng tài khoản đã lưu trong cấu hình (mã thông báo chỉ giữ trong bộ nhớ)" req "LoginIn";
    POST "/api/v1/gdt/logout" => gd::logout, Perm(F::Trade, A::USE), "Đóng phiên Cổng hóa đơn điện tử" body Empty;
    GET "/api/v1/gdt/status" => gd::status, Perm(F::Trade, A::USE), "Tình trạng đăng nhập Cổng hóa đơn điện tử";
    GET "/api/v1/gdt/account" => gda::get, Perm(F::Settings, A::USE), "Tài khoản Cổng đã lưu trong cấu hình: tên đăng nhập và tình trạng (không trả mật khẩu)" res "GdtAccountView";
    PUT "/api/v1/gdt/account" => gda::put, Perm(F::Settings, A::EDIT), "Lưu hoặc thay tài khoản Cổng dùng chung của dữ liệu này (mật khẩu mã hóa, ngoài tệp dữ liệu)" req "GdtAccountInput" res "GdtAccountView";
    DELETE "/api/v1/gdt/account" => gda::delete, Perm(F::Settings, A::EDIT), "Xóa tài khoản Cổng đã lưu" res "GdtAccountView";
    POST "/api/v1/gdt/sync" => gds::sync_disabled, Perm(F::Trade, A::CREATE), "Đường cũ lưu danh sách Cổng vào hộp chờ nhập: tắt từ Lô 103 (hóa đơn Cổng không lưu vào dữ liệu kế toán)" body Empty;
    GET "/api/v1/ai/status" => ai::status, Auth, "Tình trạng Trợ lý AI và quyền của người dùng";
    GET "/api/v1/ai/settings" => ai::get_settings, Admin, "Cấu hình Trợ lý AI (không trả khóa API)";
    PUT "/api/v1/ai/settings" => ai::put_settings, Admin, "Đổi cấu hình Trợ lý AI: nhà cung cấp, mô hình, khóa API của công ty, hạn mức, tắt khẩn" req "SettingIn";
    POST "/api/v1/ai/settings/test" => ai::test_settings, Admin, "Gọi thử mô hình đã cấu hình" body Empty;
    GET "/api/v1/ai/memory" => ai::get_memory, Perm(F::AiAssistant, A::USE), "Ghi nhớ của công ty và của người dùng";
    PUT "/api/v1/ai/memory/user" => ai::put_memory_user, Perm(F::AiAssistant, A::USE), "Sửa ghi nhớ của người dùng" req "MemoryIn";
    PUT "/api/v1/ai/memory/company" => ai::put_memory_company, Perm(F::AiSkills, A::APPROVE), "Sửa ghi nhớ của công ty" req "MemoryIn";
    GET "/api/v1/ai/conversations" => ai::list_conversations, Perm(F::AiAssistant, A::USE), "Các cuộc trò chuyện của người dùng";
    POST "/api/v1/ai/conversations" => ai::create_conversation, Perm(F::AiAssistant, A::USE), "Mở cuộc trò chuyện mới" opt_req "ConvIn";
    GET "/api/v1/ai/conversations/{id}" => ai::get_conversation, Perm(F::AiAssistant, A::USE), "Tin nhắn, tệp và bản xem trước của một cuộc trò chuyện";
    PUT "/api/v1/ai/conversations/{id}" => ai::rename_conversation, Perm(F::AiAssistant, A::USE), "Đổi tên cuộc trò chuyện" req "ConvIn";
    DELETE "/api/v1/ai/conversations/{id}" => ai::delete_conversation, Perm(F::AiAssistant, A::USE), "Xóa cuộc trò chuyện (chứng từ nháp đã lập vẫn giữ)";
    POST "/api/v1/ai/files" => ai::create_file, Perm(F::AiAssistant, A::USE), "Bắt đầu gửi một tệp đính kèm (xlsx, xls, csv, xml, zip, pdf)" req "FileIn";
    POST "/api/v1/ai/files/{id}/chunk" => ai::append_file, Perm(F::AiAssistant, A::USE), "Gửi một đoạn tệp (byte thô, tối đa 512 KB)" body File;
    POST "/api/v1/ai/conversations/{id}/turns" => ai::start_turn, Perm(F::AiAssistant, A::USE), "Gửi câu hỏi cho trợ lý (chạy nền, hỏi lại bằng mã lượt)" req "TurnIn";
    GET "/api/v1/ai/turns/{id}" => ai::get_turn, Perm(F::AiAssistant, A::USE), "Tình trạng một lượt và các lần gọi công cụ";
    POST "/api/v1/ai/turns/{id}/cancel" => ai::cancel_turn, Perm(F::AiAssistant, A::USE), "Dừng lượt trả lời đang chạy của mình (AI-03)" body Empty res "OkOut";
    GET "/api/v1/ai/turns" => ai::list_turns, Perm(F::AiSkills, A::APPROVE), "Nhật ký lượt của trợ lý" flags[CompanyOnly];
    POST "/api/v1/ai/previews/{id}/draft" => ai::draft_preview, Perm(F::AiAssistant, A::USE), "Tạo chứng từ nháp (hoặc hóa đơn chờ nhập) từ bản xem trước" body Empty flags[Idem];
    POST "/api/v1/ai/previews/{id}/discard" => ai::discard_preview, Perm(F::AiAssistant, A::USE), "Bỏ bản xem trước" body Empty flags[Idem];
    GET "/api/v1/ai/drafts" => ai::list_drafts, Perm(F::AiAssistant, A::USE), "Chứng từ do AI lập, chờ duyệt";
    GET "/api/v1/ai/drafts/by-voucher/{id}" => ai::voucher_backlink, Auth, "Chứng từ này có do trợ lý lập không, từ cuộc trò chuyện nào" flags[ReadsLedger];
    GET "/api/v1/ai/skills" => ais::list_skills, Perm(F::AiSkills, A::USE), "Danh sách kỹ năng trợ lý";
    POST "/api/v1/ai/skills" => ais::create_skill, Perm(F::AiSkills, A::CREATE), "Soạn kỹ năng mới (SKILL.md)" req "SkillIn" flags[Idem];
    POST "/api/v1/ai/skills/import" => ais::import_package, Perm(F::AiSkills, A::CREATE), "Nhập gói kỹ năng hoặc plugin (.zip)" body File flags[Idem];
    POST "/api/v1/ai/skills/from-conversation" => ais::from_conversation, Perm(F::AiSkills, A::CREATE), "Lưu cuộc trò chuyện thành kỹ năng cá nhân (bản soạn)" req "FromConvIn" flags[Idem];
    GET "/api/v1/ai/skills/{id}" => ais::get_skill, Perm(F::AiSkills, A::USE), "Xem một kỹ năng";
    PUT "/api/v1/ai/skills/{id}" => ais::update_skill, Perm(F::AiSkills, A::CREATE), "Sửa kỹ năng đang soạn hoặc chạy thử" req "SkillIn";
    DELETE "/api/v1/ai/skills/{id}" => ais::delete_skill, Perm(F::AiSkills, A::CREATE), "Xóa kỹ năng đang soạn hoặc chạy thử";
    POST "/api/v1/ai/skills/{id}/status" => ais::set_skill_status, Perm(F::AiSkills, A::USE), "Chuyển trạng thái kỹ năng (chạy thử, gửi duyệt, duyệt, ngừng dùng)" req "StatusIn" flags[Idem];
    GET "/api/v1/ai/skills/{id}/export" => ais::export_skill, Perm(F::AiSkills, A::USE), "Xuất kỹ năng thành gói .zip";
    GET "/api/v1/ai/plugins" => ais::list_plugins, Perm(F::AiSkills, A::USE), "Danh sách plugin trợ lý";
    POST "/api/v1/ai/plugins/{id}/status" => ais::set_plugin_status, Perm(F::AiSkills, A::USE), "Duyệt, ngừng hoặc dùng lại plugin" req "StatusIn" flags[Idem];
    GET "/api/v1/ai/plugins/{id}/export" => ais::export_plugin, Perm(F::AiSkills, A::USE), "Xuất plugin thành gói .zip";
    GET "/api/v1/gdt/invoices" => gd::list, Perm(F::Trade, A::USE), "Danh sách hóa đơn điện tử chờ nhập (mua vào hoặc bán ra)";
    POST "/api/v1/gdt/invoices/import" => gd::import_xml, Perm(F::Trade, A::CREATE), "Nhập tệp XML hoặc ZIP hóa đơn của người dùng hoặc của TVAN vào hộp chờ nhập" body File flags[Idem];
    POST "/api/v1/gdt/invoices/{id}/fetch-xml" => gd::fetch_xml, Perm(F::Trade, A::CREATE), "Tải XML của một hóa đơn từ Cổng" body Empty flags[Idem];
    GET "/api/v1/gdt/invoices/{id}/xml" => gd::download_xml, Perm(F::Trade, A::USE), "Tải tệp XML của một hóa đơn";
    POST "/api/v1/gdt/invoices/{id}/draft" => gd::draft, Perm(F::Trade, A::CREATE), "Dựng chứng từ nháp từ hóa đơn điện tử (không ghi sổ)" body Empty flags[Idem];
    POST "/api/v1/gdt/query" => gds::query, Perm(F::Trade, A::CREATE), "Tra cứu danh sách hóa đơn trên Cổng, không lưu (tối đa 10 trang mỗi lần gọi; Lô 103)" req "QueryIn";
    POST "/api/v1/gdt/detail" => gds::detail_of, Perm(F::Trade, A::CREATE), "Chi tiết JSON của một hóa đơn trên Cổng, không lưu (Lô 103)" req "KeyIn";
    POST "/api/v1/gdt/parse" => gds::parse_files, Perm(F::Trade, A::CREATE), "Đọc tệp XML hoặc ZIP hóa đơn thành dòng dataset, không lưu (Lô 103)" body File;
    POST "/api/v1/gdt/draft-from" => gds::draft_from, Perm(F::Trade, A::CREATE), "Dựng chứng từ nháp từ một hóa đơn của dataset, không ghi sổ (Lô 103)" req "DraftFromIn";
    POST "/api/v1/gdt/suggest" => gds::suggest, Perm(F::Trade, A::CREATE), "Gợi ý mã hàng, kho, tài khoản, bộ phận, khoản mục cho một hóa đơn mua vào, kèm số phiếu làm căn cứ; chỉ đọc, không lưu hóa đơn (26/12/2026)" req "SuggestIn" res "SuggestAnswer";
    POST "/api/v1/gdt/booked" => gds::booked, Perm(F::Trade, A::USE), "Số chứng từ đã ghi sổ cho từng hóa đơn của dataset, chỉ đọc (Lô 103)" req "BookedIn";
    POST "/api/v1/gdt/skipped" => gds::skipped, Perm(F::Trade, A::USE), "Hóa đơn của dataset đã đánh dấu không lập chứng từ, kèm lý do (TX-04)" req "BookedIn";
    PUT "/api/v1/gdt/skipped" => gds::set_skip, Perm(F::Trade, A::CREATE), "Đánh dấu không lập chứng từ (có lý do) hoặc bỏ đánh dấu; không đổi sổ, tờ khai, bảng kê (TX-04)" req "SkipIn" res "OkOut";
    POST "/api/v1/gdt/tvan/info" => tv::info, Perm(F::Trade, A::USE), "Nhà cung cấp, mã tra cứu, lý do chưa xem được (why) và trang tra cứu bản gốc của một hóa đơn; read_xml: thiếu mã thì đọc XML của Cổng, kể cả với nhà VAB chưa tải được, và trả xml vừa đọc (26/12/2026)" req "TvanIn";
    POST "/api/v1/gdt/tvan/captcha" => tv::captcha, Perm(F::Trade, A::USE), "Lấy ảnh mã xác nhận của nhà cung cấp hóa đơn để người dùng tự nhập (26/12/2026)" req "TvanIn";
    POST "/api/v1/gdt/tvan/pdf" => tv::pdf, Perm(F::Trade, A::USE), "Tải bản thể hiện PDF gốc từ nhà cung cấp hóa đơn, kèm mã xác nhận đã nhập nếu cần, không lưu; đầu mục X-VAB-Match kê các trường đã khớp (seller, series, number) (26/12/2026)" req "TvanIn";
    POST "/api/v1/gdt/item-map" => gd::item_map_put, Perm(F::Trade, A::CREATE), "Ghi ánh xạ mã hàng của bên bán sang mã hàng VAB" req "ItemMapIn" flags[Idem];
    GET "/api/v1/reports/trade/lines" => gd::trade_lines, Perm(F::Reports, A::USE), "Chi tiết hàng hóa, dịch vụ mua bán: đơn vị tính, số lượng, đơn giá, giá nhập kho" flags[ReadsLedger];
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn no_endpoint_is_declared_twice() {
        let mut seen = BTreeSet::new();
        for ep in ENDPOINTS {
            assert!(
                seen.insert((ep.method, ep.path)),
                "{} {} is declared twice",
                ep.method,
                ep.path
            );
        }
    }

    #[test]
    fn router_builds_from_the_table() {
        let _ = routes();
        assert!(ENDPOINTS.iter().all(|e| e.path.starts_with("/api/v1/")));
        assert!(
            ENDPOINTS
                .iter()
                .all(|e| matches!(e.method, "GET" | "POST" | "PUT" | "DELETE"))
        );
    }

    #[test]
    fn untyped_answers_only_decrease() {
        let files: [(&str, &str, usize); 40] = [
            ("handlers_fx_issue", include_str!("handlers_fx_issue.rs"), 0),
            (
                "handlers_contracts",
                include_str!("handlers_contracts.rs"),
                0,
            ),
            ("handlers_loans", include_str!("handlers_loans.rs"), 0),
            ("handlers_deferred", include_str!("handlers_deferred.rs"), 0),
            ("handlers_general", include_str!("handlers_general.rs"), 0),
            ("handlers_custody", include_str!("handlers_custody.rs"), 0),
            ("handlers_costing", include_str!("handlers_costing.rs"), 0),
            (
                "handlers_cash_forecast",
                include_str!("handlers_cash_forecast.rs"),
                0,
            ),
            (
                "handlers_production",
                include_str!("handlers_production.rs"),
                0,
            ),
            ("handlers_ext101h", include_str!("handlers_ext101h.rs"), 0),
            ("handlers_branch", include_str!("handlers_branch.rs"), 0),
            ("handlers_cashitem", include_str!("handlers_cashitem.rs"), 0),
            ("handlers_pairs", include_str!("handlers_pairs.rs"), 0),
            ("handlers_dimextra", include_str!("handlers_dimextra.rs"), 0),
            (
                "handlers_catalog_ext",
                include_str!("handlers_catalog_ext.rs"),
                0,
            ),
            ("handlers_assets", include_str!("handlers_assets.rs"), 0),
            ("handlers_bank", include_str!("handlers_bank.rs"), 0),
            ("handlers_bankacct", include_str!("handlers_bankacct.rs"), 0),
            ("handlers_books", include_str!("handlers_books.rs"), 0),
            ("handlers_cash", include_str!("handlers_cash.rs"), 0),
            (
                "handlers_cashcount",
                include_str!("handlers_cashcount.rs"),
                0,
            ),
            ("handlers_cit", include_str!("handlers_cit.rs"), 0),
            ("handlers_core", include_str!("handlers_core.rs"), 1),
            (
                "handlers_dimensions",
                include_str!("handlers_dimensions.rs"),
                0,
            ),
            ("handlers_export", include_str!("handlers_export.rs"), 0),
            ("handlers_import", include_str!("handlers_import.rs"), 0),
            ("handlers_partners", include_str!("handlers_partners.rs"), 0),
            ("handlers_payroll", include_str!("handlers_payroll.rs"), 0),
            ("handlers_prodcost", include_str!("handlers_prodcost.rs"), 0),
            (
                "handlers_recurring",
                include_str!("handlers_recurring.rs"),
                0,
            ),
            ("handlers_stock", include_str!("handlers_stock.rs"), 0),
            (
                "handlers_stock_doc",
                include_str!("handlers_stock_doc.rs"),
                0,
            ),
            (
                "handlers_taxreturn",
                include_str!("handlers_taxreturn.rs"),
                0,
            ),
            ("handlers_gdt", include_str!("handlers_gdt.rs"), 0),
            (
                "handlers_gdt_account",
                include_str!("handlers_gdt_account.rs"),
                0,
            ),
            ("handlers_gdt_ds", include_str!("handlers_gdt_ds.rs"), 1),
            ("handlers_ai", include_str!("handlers_ai.rs"), 0),
            (
                "handlers_ai_skills",
                include_str!("handlers_ai_skills.rs"),
                0,
            ),
            ("handlers_trade", include_str!("handlers_trade.rs"), 0),
            ("handlers_vat", include_str!("handlers_vat.rs"), 0),
        ];
        for (name, src, max) in files {
            let n = src.matches("Json<Value>").count();
            assert!(
                n <= max,
                "{name}: {n} answers are `Json<Value>` (limit {max}); type the new answer (ToSchema + `res` in the table)"
            );
            assert!(
                n == max,
                "{name}: only {n} untyped answers are left; lower its limit {max} in this test"
            );
        }
    }
}
