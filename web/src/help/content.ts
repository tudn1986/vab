
export interface HelpLink { label: string; m: string; t?: string }
export interface HelpTopic {
  id: string;
  group: string;
  title: string;
  summary: string;
  steps?: string[];
  screens?: [string, string][];
  notes?: string[];
  limits?: string[];
  links?: HelpLink[];
}

export const HELP_GROUPS = ["Bắt đầu", "Nghiệp vụ hằng ngày", "Cuối kỳ và báo cáo", "Danh mục, hệ thống, AI", "Tra cứu"];

export const HELP_TOPICS: HelpTopic[] = [
  {
    id: "start", group: "Bắt đầu", title: "Bắt đầu với VAB",
    summary: "VAB là phần mềm ghi sổ kế toán, lập báo cáo tài chính và báo cáo quản trị theo chế độ kế toán Việt Nam. Màn hình chia theo phân hệ ở cột trái; mỗi phân hệ mở ra tab Quy trình, là sơ đồ các bước nghiệp vụ, bấm vào bước nào thì làm bước đó.",
    steps: [
      "Kiểm tra thông tin doanh nghiệp và chế độ kế toán của dữ liệu (Thiết lập, Thông tin doanh nghiệp).",
      "Khai báo danh mục: hệ thống tài khoản, khách hàng, nhà cung cấp, nhân viên, vật tư hàng hóa, kho, tài khoản ngân hàng (Danh mục).",
      "Nhập số dư ban đầu của các tài khoản (Tổng hợp, Số dư ban đầu); tồn kho đầu kỳ nhập theo từng mặt hàng, từng kho.",
      "Tạo người dùng, gán vai trò và quyền, đặt cách đánh số chứng từ (Thiết lập).",
      "Hằng ngày: lập chứng từ ở các phân hệ Tiền mặt, Tiền gửi, Mua hàng, Bán hàng, Kho.",
      "Cuối kỳ: làm theo chủ đề Công việc cuối kỳ, rồi xem Bảng cân đối tài khoản và Báo cáo tài chính.",
    ],
    notes: [
      "Nhập số dư ban đầu xong mới lập chứng từ phát sinh. Sửa số dư ban đầu khi sổ đã có phát sinh thì VAB hỏi lý do.",
      "Công nợ bằng ngoại tệ nhập ở thẻ công nợ, chọn loại tiền rồi nhập hai trong ba số: nguyên tệ, tỷ giá, số đồng. Khoản trả trước nằm ngược bên, có nhãn Ứng trước.",
      "Sửa số dư ban đầu sau khi đã thu, trả ngoại tệ thì hộp xác nhận nêu các chứng từ đã tính theo số cũ. VAB không tính lại chúng; phần chênh được xử lý khi đánh giá lại cuối kỳ.",
      "Nhập số dư từ Excel mặc định chỉ thay đúng tài khoản, đối tượng, loại tiền có trong tệp.",
      "Làm đủ danh mục trước giúp các báo cáo công nợ, tồn kho, chi tiết tài khoản ra đúng theo đối tượng.",
      "Nút Cập nhật ở góc phải đầu trang của mọi danh sách, sổ, báo cáo lấy lại số liệu mới nhất, giữ nguyên kỳ và bộ lọc đang chọn.",
      "Hình ở màn đăng nhập là hình trang trí. Bản đồ vẽ lại theo Bản đồ hành chính Việt Nam tỷ lệ 1:9.000.000, Cục Đo đạc, Bản đồ và Thông tin địa lý Việt Nam, cập nhật tháng 10/2026.",
    ],
    links: [
      { label: "Thông tin doanh nghiệp", m: "system", t: "company" },
      { label: "Hệ thống tài khoản", m: "catalog", t: "accounts" },
      { label: "Số dư ban đầu", m: "general", t: "opening" },
    ],
  },
  {
    id: "principles", group: "Bắt đầu", title: "Chứng từ: cất, ghi sổ, bỏ ghi",
    summary: "Mọi số liệu trên sổ đều đi từ chứng từ đã ghi sổ. Chứng từ có các trạng thái Nháp, Chờ duyệt, Đã duyệt, Đã ghi sổ, Đã hủy.",
    steps: [
      "Cất (nháp): lưu chứng từ nhưng chưa vào sổ, chưa ảnh hưởng báo cáo.",
      "Cất và ghi sổ: chứng từ vào Sổ nhật ký chung, Sổ cái và các sổ chi tiết.",
      "Bỏ ghi: đưa chứng từ ra khỏi sổ để sửa; VAB bắt buộc ghi lý do.",
      "Đảo chứng từ: lập bút toán ngược để điều chỉnh mà vẫn giữ chứng từ gốc; cũng bắt buộc lý do.",
      "Hủy: chứng từ không còn hiệu lực nhưng vẫn giữ vết để tra soát.",
    ],
    notes: [
      "Kỳ đã khóa sổ thì không ghi, bỏ ghi hay sửa chứng từ trong kỳ đó được. Muốn sửa phải mở khóa kỳ (người có quyền).",
      "Chứng từ do Trợ lý AI lập luôn ở trạng thái nháp hoặc chờ duyệt; người dùng xem lại rồi mới ghi sổ. AI không tự ghi sổ.",
      "Hướng dẫn của kế toán trưởng: chỉ dùng Đảo chứng từ cho kỳ đã báo cáo; trong kỳ đang mở thì Bỏ ghi, sửa, ghi lại cho sổ gọn.",
      "Số chứng từ: khi lập, VAB gợi ý số kế tiếp theo quy tắc đánh số; gõ đè để đặt số tay (tối đa 20 ký tự, không trùng chứng từ khác cùng loại). Chứng từ đã ghi sổ đổi số bằng nút Sửa số ở đầu chứng từ: cần quyền bỏ ghi, lý do, kỳ còn mở. Sổ cái giữ số cũ làm dấu vết, các sổ và báo cáo hiện số mới; nhật ký ghi số cũ, số mới, lý do.",
    ],
    links: [{ label: "Tất cả chứng từ", m: "general", t: "list" }, { label: "Nhật ký truy cập", m: "system", t: "audit" }],
  },
  {
    id: "regime", group: "Bắt đầu", title: "Chế độ kế toán áp dụng",
    summary: "Mỗi bộ dữ liệu theo một chế độ kế toán. VAB đọc chế độ từ thông tin doanh nghiệp và tự đổi hệ thống tài khoản, mẫu sổ, mẫu báo cáo tài chính cho phù hợp.",
    screens: [
      ["Thông tư 99/2025/TT-BTC", "Chế độ kế toán doanh nghiệp, thay Thông tư 200/2014/TT-BTC từ năm tài chính 2026. Báo cáo tài chính B01, B02, B03, thuyết minh B09."],
      ["Thông tư 133/2016/TT-BTC", "Doanh nghiệp nhỏ và vừa."],
      ["Thông tư 58/2026/TT-BTC", "Doanh nghiệp siêu nhỏ; có thêm nhóm sổ S1-DNSN đến S4-DNSN trong phân hệ Báo cáo."],
    ],
    notes: [
      "Chọn chế độ ngay khi tạo dữ liệu. Đổi chế độ giữa năm làm số liệu so sánh khó đối chiếu, nên chỉ đổi từ đầu năm tài chính.",
      "Tên các tài khoản, mẫu biểu trên màn hình là của chế độ đang áp dụng; nếu thấy khác thông tư mình dùng, kiểm tra lại thông tin doanh nghiệp.",
    ],
    links: [{ label: "Thông tin doanh nghiệp", m: "system", t: "company" }, { label: "Hệ thống tài khoản", m: "catalog", t: "accounts" }],
  },
  {
    id: "cash", group: "Nghiệp vụ hằng ngày", title: "Tiền mặt",
    summary: "Ghi thu, chi tiền mặt tại quỹ (TK 111), theo dõi sổ quỹ và kiểm kê quỹ.",
    steps: [
      "Thu tiền: lập phiếu thu (PT), chọn đối tượng nộp tiền, tài khoản đối ứng (ví dụ Có 131 khi khách trả nợ).",
      "Chi tiền: lập phiếu chi (PC), chọn người nhận, tài khoản đối ứng (ví dụ Nợ 331 khi trả nhà cung cấp).",
      "Gắn mục thu, chi nếu doanh nghiệp theo dõi dòng tiền theo mục.",
      "Cuối ngày hoặc cuối kỳ xem Sổ quỹ tiền mặt, đối chiếu với tiền thực tế; lập biên bản Kiểm kê quỹ khi cần.",
    ],
    screens: [
      ["Thu, chi tiền", "Danh sách phiếu thu, phiếu chi; lọc, in, hủy hàng loạt."],
      ["Sổ quỹ tiền mặt", "Mẫu S07-DN; Sổ chi tiết quỹ là S07a-DN."],
      ["Kiểm kê quỹ", "Biên bản kiểm kê, chênh lệch thừa thiếu."],
      ["Tính tỷ giá xuất quỹ", "Quỹ ngoại tệ: tính tỷ giá ghi sổ khi chi theo bình quân gia quyền di động hoặc đích danh, ghi chênh lệch vào 515 hoặc 635."],
    ],
    notes: [
      "Quỹ tiền mặt không được âm. Sổ quỹ âm thường do lập phiếu chi trước phiếu thu cùng ngày hoặc thiếu số dư đầu kỳ.",
      "Khoản chi từ 5 triệu đồng trở lên nên thanh toán không dùng tiền mặt để được khấu trừ thuế GTGT; điều kiện chi phí được trừ khi tính thuế TNDN xem theo quy định hiện hành.",
    ],
    links: [{ label: "Lập phiếu thu, phiếu chi", m: "cash", t: "list" }, { label: "Sổ quỹ tiền mặt", m: "cash", t: "book" }, { label: "Sổ cái", m: "general", t: "ledger" }],
  },
  {
    id: "bank", group: "Nghiệp vụ hằng ngày", title: "Tiền gửi ngân hàng",
    summary: "Ghi thu (báo có, BC), chi (báo nợ, BN) qua tài khoản ngân hàng (TK 112), đối chiếu sổ phụ, chuyển tiền nội bộ, theo dõi khế ước vay, cho vay và dự báo dòng tiền.",
    steps: [
      "Khai báo tài khoản ngân hàng ở Danh mục trước khi lập chứng từ.",
      "Thu tiền gửi (BC) khi khách chuyển khoản; Chi tiền gửi (BN) khi trả nhà cung cấp, nộp thuế, trả lương.",
      "Chuyển tiền giữa hai tài khoản của doanh nghiệp, hoặc rút tiền về quỹ: dùng Chuyển tiền nội bộ.",
      "Nhập sao kê từ Excel ở Đối chiếu ngân hàng rồi bấm Tự động ghép. Dòng chưa có chứng từ thì chọn và bấm Lập chứng từ: VAB ghi sổ và ghép luôn.",
      "Cuối tháng Đối chiếu ngân hàng: so số dư sổ với sổ phụ, tìm khoản chênh lệch.",
      "Cuối tháng Tính lãi và ghi sổ ở Khế ước vay, cho vay; đối chiếu số lãi với thông báo của ngân hàng trước khi ghi.",
    ],
    screens: [
      ["Sổ tiền gửi ngân hàng", "Mẫu S08-DN, theo từng tài khoản ngân hàng."],
      ["Đối chiếu ngân hàng", "Ghép một hoặc nhiều dòng sao kê với một hoặc nhiều dòng sổ có tổng bằng nhau. Tài khoản theo dõi ngoại tệ thì chọn loại tiền để đối chiếu theo nguyên tệ."],
      ["Quy tắc hạch toán", "Khai từ khóa trong diễn giải sao kê và TK đối ứng; bấm Lập loạt theo quy tắc để lập một lượt các khoản như phí ngân hàng, lãi tiền gửi."],
      ["Khế ước vay, cho vay", "Lịch trả gốc, các lần đổi lãi suất, nhận nợ, trả nợ; tính lãi theo dư nợ từng ngày và ghi sổ Nợ 635 / Có 335 (cho vay: Nợ 1388 / Có 515)."],
      ["Dự báo dòng tiền", "Số dư tiền cộng công nợ đến hạn, gốc và lãi khế ước, chứng từ định kỳ, khoản dự kiến nhập tay; theo tuần hoặc tháng. Không ghi sổ."],
    ],
    notes: ["Số dư TK 112 trên Bảng cân đối tài khoản phải bằng tổng số dư sổ phụ các ngân hàng tại ngày khóa sổ; làm đối chiếu ngân hàng trước khi khóa kỳ."],
    links: [{ label: "Thu, chi tiền gửi", m: "bank", t: "list" }, { label: "Đối chiếu ngân hàng", m: "bank", t: "rec" }, { label: "Khế ước vay, cho vay", m: "bank", t: "loans" }, { label: "Dự báo dòng tiền", m: "bank", t: "forecast" }, { label: "Tài khoản ngân hàng", m: "catalog", t: "banks" }],
  },
  {
    id: "buy", group: "Nghiệp vụ hằng ngày", title: "Mua hàng",
    summary: "Ghi mua hàng hóa, dịch vụ từ khâu hóa đơn đầu vào đến công nợ phải trả (TK 331), thuế GTGT đầu vào (TK 133) và nhập kho.",
    steps: [
      "Lấy hóa đơn đầu vào: Hóa đơn chờ nhập nhận hóa đơn điện tử từ cổng của cơ quan thuế hoặc tệp XML, ZIP; VAB dựng sẵn chứng từ nháp để bạn xem lại. Lưu tài khoản Cổng một lần ở Thiết lập, Cổng hóa đơn điện tử thì mỗi lần tra cứu chỉ nhập mã xác nhận.",
      "Xem bản gốc hóa đơn: nút PDF ở Hóa đơn chờ nhập mở một cửa sổ riêng với bản do nhà cung cấp hóa đơn phát hành. Mỗi dữ liệu kế toán một cửa sổ, nhớ cỡ và vị trí; bấm PDF ở hóa đơn khác thì cửa sổ đó đổi theo; đăng xuất hoặc hết phiên thì tệp đang xem được bỏ; VAB không lưu tệp. Trình duyệt chặn cửa sổ bật lên thì VAB hiện hóa đơn ngay trong trang và chỉ cách cho phép.",
      "Bản gốc hóa đơn: MISA meInvoice, ehoadondientu.com, ACMAN, Bkav, WinInvoice, MyInvoice, VietInvoice, VinInvoice, Kaike, Home Casta, CloudInvoice, KiotViet, Sapo hiện ngay; Viettel, EasyInvoice, VNPT, PVOIL, Petrolimex, FAST, Thái Sơn, CyberBill, Vin-Hoadon cần bạn nhập mã xác nhận theo ảnh trước. Dòng đối chiếu trên bản gốc màu xanh khi người bán, ký hiệu và số hóa đơn đều khớp với hóa đơn đang xem, màu vàng khi còn trường chưa đối chiếu được; tệp là hóa đơn khác thì VAB không hiện.",
      "Chưa xem được bản gốc: VAB nói vì sao. Thiếu mã tra cứu (đã đăng nhập Cổng thì VAB tìm cả trong tệp XML) thì nhập mã trong thư báo, hoặc chép lời nhắn nhờ người bán gửi; mã trên dữ liệu không ra đúng tệp thì dùng Nhập mã khác. Nhà cung cấp chỉ xem ở trang của họ (FPT, EFY, Hilo, M-Invoice, điện lực...) thì VAB kê đúng các ô trang đó đòi, có nút chép và lối mở trang. Thẻ Bản VAB dựng (dựng từ dữ liệu Cổng, in hoặc lưu PDF được) luôn xem được.",
      "Gợi ý khi lập phiếu mua từ hóa đơn: tên hàng, số lượng, đơn giá, tiền, thuế lấy đúng hóa đơn. Mã hàng, kho, TK Nợ, bộ phận, khoản mục: VAB xem các phiếu đã ghi, ô nào các lần trước ghi giống nhau thì điền sẵn và tô nền xanh, ô còn phân vân để trống kèm nhãn cam để bạn chọn. Mọi ô đều sửa, xóa được; bấm Căn cứ để xem từng phiếu cũ. Mức Điền sẵn, Chỉ hiện, Tắt đặt ở Hóa đơn chờ nhập, Cấu hình tra cứu Cổng.",
      "Ô VAB điền mà chưa ai xem vẫn cất được; tìm lại ở Chứng từ mua hàng bằng mẫu Còn ô chưa xem, mở phiếu rồi bấm Đã xem cả phiếu.",
      "Nhiều hóa đơn quen thuộc: Lập loạt chứng từ ở Hóa đơn chờ nhập ghi mỗi hóa đơn thành một chứng từ mua; hóa đơn thiếu nhà cung cấp, mã hàng, kho hoặc có điều cần xem được để lại kèm lý do.",
      "Lập chứng từ mua hàng: chọn nhà cung cấp, mặt hàng, kho nhập, thuế suất; có thể ghi kèm phiếu nhập kho.",
      "Hàng về trước, hóa đơn về sau: lập chứng từ mua không kèm hóa đơn, khi hóa đơn về dùng Nhận hóa đơn. Chứng từ ngoại tệ cũng nhận được: tiền thuế quy đổi theo tỷ giá trên hóa đơn, giá nhập kho giữ theo ngày nhận hàng.",
      "Hóa đơn về trước, hàng chưa về: ghi Hàng đi đường (TK 151), khi hàng về thì nhập kho.",
      "Chi phí mua hàng (vận chuyển, bốc xếp) phân bổ vào giá nhập theo số lượng hoặc giá trị; khoản trả bằng ngoại tệ chọn loại tiền, tỷ giá.",
      "Hàng nhập khẩu có cước quốc tế, bảo hiểm trả cho bên khác: ghi ở Phí trước thông quan ngay trên chứng từ mua. Phí vào giá tính thuế và giá nhập kho; VAB lập cho mỗi khoản một chứng từ chi phí mua hàng, Có 331 của bên nhận phí, và sửa, hủy theo chứng từ mua.",
      "Trả lại, giảm giá hàng mua khi có hàng hỏng hoặc chiết khấu sau mua.",
      "Trả tiền nhà cung cấp, đối trừ chứng từ, rồi xem Công nợ phải trả, Sổ chi tiết công nợ (S31-DN), Đối chiếu công nợ.",
      "Công nợ phải trả bằng ngoại tệ: ở màn công nợ chọn loại tiền để xem số nguyên tệ; ở Sổ chi tiết công nợ chọn loại tiền để xem sổ S32-DN.",
    ],
    screens: [
      ["Đơn mua hàng, Hợp đồng mua", "Theo dõi đặt hàng, số đã nhận, số còn lại."],
      ["Chứng từ mua hàng", "Danh sách, lọc theo trạng thái, theo nhân viên mua hàng."],
      ["Báo cáo", "Báo cáo mua hàng theo mặt hàng, nhà cung cấp, nhân viên."],
    ],
    notes: [
      "Thuế GTGT đầu vào chỉ khấu trừ khi có hóa đơn hợp lệ; hóa đơn từ 5 triệu đồng trở lên phải có chứng từ thanh toán không dùng tiền mặt.",
      "Đối chiếu công nợ nhà cung cấp ít nhất mỗi quý và trước khi lập báo cáo năm.",
    ],
    limits: [
      "Nhận hóa đơn sau chưa làm cho chứng từ lập trước lô 101h và hóa đơn toàn thuế suất 0% hoặc không chịu thuế.",
      "Hàng đi đường chưa làm cho mặt hàng tính giá đích danh.",
      "Lập loạt chứng từ không nhận hóa đơn ngoại tệ và hóa đơn giảm; chưa gộp nhiều hóa đơn của một nhà cung cấp vào một chứng từ.",
      "Chi phí mua hàng bằng ngoại tệ không kèm hóa đơn GTGT: có hóa đơn GTGT thì ghi bằng đồng.",
      "Chưa có thông báo công nợ cho nhà cung cấp.",
    ],
    links: [{ label: "Hóa đơn chờ nhập", m: "buy", t: "inbox" }, { label: "Chứng từ mua hàng", m: "buy", t: "list" }, { label: "Công nợ phải trả", m: "buy", t: "debt" }],
  },
  {
    id: "sell", group: "Nghiệp vụ hằng ngày", title: "Bán hàng",
    summary: "Ghi bán hàng hóa, dịch vụ, doanh thu (TK 511), thuế GTGT đầu ra (TK 3331), giá vốn (TK 632) và công nợ phải thu (TK 131).",
    steps: [
      "Báo giá, đơn bán hàng, hợp đồng bán (nếu doanh nghiệp theo dõi).",
      "Lập chứng từ bán hàng: chọn khách hàng, mặt hàng, kho xuất; VAB ghi doanh thu, thuế và xuất kho tính giá vốn.",
      "Trả lại, giảm giá hàng bán khi khách trả hàng hoặc được giảm giá sau bán.",
      "Thu tiền khách hàng hoặc thu tiền theo hóa đơn, đối trừ chứng từ.",
      "Xem Công nợ phải thu, Sổ chi tiết công nợ (S31-DN), Đối chiếu công nợ; Lãi lỗ theo đơn hàng.",
      "Công nợ phải thu bằng ngoại tệ: ở màn công nợ chọn loại tiền để xem số nguyên tệ; ở Sổ chi tiết công nợ chọn loại tiền để xem sổ S32-DN.",
    ],
    screens: [["Doanh thu chưa thực hiện", "Khoản thu trước nhiều kỳ (TK 3387), phân bổ dần vào doanh thu."]],
    notes: [
      "Mặt hàng tính giá đích danh: lập phiếu xuất kho chọn lô ở phân hệ Kho trước, rồi ghi hóa đơn bán không qua kho.",
      "Giá vốn của hàng tính bình quân cuối kỳ chỉ chính xác sau khi chạy Tính giá xuất kho cuối kỳ.",
    ],
    links: [{ label: "Chứng từ bán hàng", m: "sell", t: "list" }, { label: "Công nợ phải thu", m: "sell", t: "debt" }, { label: "Bảng kê hóa đơn bán ra", m: "tax", t: "output" }],
  },
  {
    id: "stock", group: "Nghiệp vụ hằng ngày", title: "Kho",
    summary: "Lập và quản lý phiếu nhập, xuất, chuyển kho có số riêng; theo dõi tồn theo mặt hàng, kho, số lô (TK 151 đến 157); tính giá xuất kho, kiểm kê, dự phòng giảm giá.",
    steps: [
      "Nhập kho: mua hàng có hóa đơn lập ở Mua hàng. Các trường hợp khác (thành phẩm, vật liệu dùng không hết, hàng gia công, góp vốn, biếu tặng…) lập ở Kho, thẻ Nhập kho: chọn loại nghiệp vụ, VAB điền sẵn tài khoản đối ứng.",
      "Xuất kho: bán hàng có hóa đơn lập ở Bán hàng. Xuất cho sản xuất, dùng nội bộ, khuyến mại, gia công, hủy hàng… lập ở thẻ Xuất kho. Cột Xuất được cho biết số lấy được vào ngày phiếu; thiếu hàng thì ô số lượng tô đỏ.",
      "Chuyển kho: thẻ Chuyển kho. Gửi đại lý thì chọn Gửi đại lý, gửi bán, tài khoản kho nhận là 157; bán được thì xuất từ kho gửi bán, không bán được thì Nhận lại hàng gửi đại lý.",
      "Hai kho xa nhau: chọn nghiệp vụ Chuyển đi, chờ kho nhận xác nhận. Hàng nằm ở kho trung chuyển; kho nhận vào thẻ Hàng đang chuyển kho ghi số thực nhận, số thiếu. Nhận nhiều đợt được, hàng quay về kho xuất cũng ghi ở đây.",
      "Hàng của khách gửi giữ hộ, thuê gia công, nhờ bán hộ: ghi ở thẻ Hàng giữ hộ, gia công. Không ghi sổ cái và không lẫn vào tồn kho của đơn vị.",
      "Chưa chắc số thì Cất nháp: phiếu có số nhưng chưa đổi tồn kho. Đủ căn cứ thì Ghi sổ kho từng phiếu, hoặc đánh dấu nhiều phiếu rồi bấm Ghi sổ.",
      "Sửa phiếu đã ghi: mở menu ba chấm, chọn Sửa. VAB ghi lại phiếu trong một lần và giữ nguyên số phiếu.",
      "Cuối kỳ: Tính giá xuất kho (xem trước từng dòng, tính tất cả hoặc chọn mặt hàng), Kiểm kê, Dự phòng giảm giá, rồi xem Đối chiếu kho và sổ cái.",
      "Có phiếu bổ sung vào ngày đã tính giá: ở Tính giá xuất kho bấm Bỏ tính giá, tính lại, chọn ngày, Xem trước để biết phiếu nào đổi giá rồi mới ghi.",
    ],
    screens: [
      ["Nhập kho, Xuất kho, Chuyển kho", "Danh sách phiếu trong kỳ, gồm cả phiếu do mua hàng, bán hàng, kiểm kê, lắp ráp lập. Lọc theo nghiệp vụ, kho, trạng thái; xem, sửa, nhân bản, bỏ ghi, hủy, in 01-VT, 02-VT."],
      ["Thứ tự trong ngày", "Sắp lại thứ tự các phiếu cùng ngày. Giá bình quân tức thời và nhập trước xuất trước đi theo thứ tự này."],
      ["Tính giá xuất kho", "Xem trước giá từng phiếu, tính, bỏ tính, tính lại; các lần đã tính; đối chiếu kho với sổ cái."],
      ["Hàng đang chuyển kho", "Phiếu chuyển đi còn hàng chưa nhận, số ngày trên đường; xác nhận nhận hàng, ghi thiếu chờ xử lý (Nợ 1381) hoặc trả về kho xuất."],
      ["Hàng giữ hộ, gia công", "Phiếu nhận, phiếu xuất, số còn giữ và sổ chi tiết theo chủ hàng, mặt hàng, số lô; in phiếu cho hai bên ký. Dùng để thuyết minh khi lập báo cáo tài chính."],
      ["Kiểm kê", "Biên bản có ban kiểm kê, phẩm chất, hàng ngoài sổ; in phiếu đếm và mẫu 05-VT. Xử lý chênh lệch ghi thiếu Nợ 1381, thừa Có 3381; có quyết định thì Ghi quyết định xử lý."],
      ["Dự phòng giảm giá", "Nhập giá trị thuần có thể thực hiện được của từng mặt hàng; VAB ghi trích thêm (Nợ 632, Có 2294) hoặc hoàn nhập phần chênh lệch."],
      ["Thẻ kho, Sổ chi tiết vật tư hàng hóa", "Thẻ kho S12-DN theo số lượng; sổ S10-DN theo số lượng và giá trị."],
      ["Báo cáo kho", "Sổ chi tiết nhập, xuất và cộng theo nghiệp vụ, tài khoản, đối tượng; tồn nhiều kho kèm mức tối thiểu; tuổi tồn, hàng chậm luân chuyển; tồn theo số lô, hạn dùng."],
      ["Định mức vật liệu, Loại nghiệp vụ kho", "Định mức dùng để lấy nhanh vật liệu vào phiếu xuất sản xuất. Loại nghiệp vụ giữ tài khoản điền sẵn, sửa được theo hệ thống tài khoản của đơn vị."],
    ],
    notes: [
      "Phương pháp tính giá mặc định là bình quân gia quyền di động; có thể chọn cách khác cho từng mặt hàng khi tạo. Giữ nhất quán trong năm. Giá tính riêng cho từng kho.",
      "VAB không cho xuất âm kho, kể cả khi lập phiếu lùi ngày mà ngày đó chưa đủ hàng.",
      "Số lô trên chứng từ mua, bán ghi ở thẻ Số lô. Bán hàng bấm Lấy lô hết hạn trước để VAB chọn lô và tách dòng. Muốn bắt buộc ghi lô thì đánh dấu Theo dõi theo số lô ở Danh mục, Vật tư hàng hóa.",
      "Dán nhiều dòng từ Excel: trên phiếu bấm Dán từ Excel. Phiếu nhập xếp cột Mã hàng, Số lượng, Đơn giá, Thành tiền, Số lô, Diễn giải.",
      "Tổng giá trị trên Tổng hợp tồn kho phải khớp số dư các TK kho trên Sổ cái. Lệch thì xem Đối chiếu kho và sổ cái trước khi khóa kỳ.",
    ],
    limits: [
      "Mặt hàng đích danh chưa chuyển kho trực tiếp được: dùng phiếu xuất chọn lô rồi phiếu nhập ở kho mới.",
      "Không đưa mặt hàng đích danh vào phiếu lắp ráp, tháo dỡ và không gộp mặt hàng đích danh.",
      "Số lô, hạn dùng chỉ theo dõi số lượng, không quyết định giá xuất. Lắp ráp, kiểm kê và tồn đầu kỳ chưa ghi số lô.",
      "Chưa có giá bình quân chung mọi kho.",
    ],
    links: [{ label: "Phiếu nhập kho", m: "stock", t: "in" }, { label: "Phiếu xuất kho", m: "stock", t: "out" }, { label: "Tính giá xuất kho", m: "stock", t: "costing" }, { label: "Kiểm kê", m: "stock", t: "stocktake" }, { label: "Hàng đang chuyển kho", m: "stock", t: "transit" }, { label: "Hàng giữ hộ, gia công", m: "stock", t: "custody" }, { label: "Báo cáo kho", m: "stock", t: "stockreports" }],
  },
  {
    id: "costing", group: "Nghiệp vụ hằng ngày", title: "Giá thành",
    summary: "Tập hợp chi phí sản xuất (TK 154), tính giá thành sản phẩm, theo dõi lệnh sản xuất, công trình, hợp đồng.",
    steps: [
      "Lập lệnh sản xuất hoặc khai báo công trình, hợp đồng làm đối tượng tập hợp chi phí.",
      "Ghi chi phí nguyên vật liệu, nhân công, sản xuất chung vào đúng đối tượng trong kỳ.",
      "Chi phí chung chưa gắn đối tượng: phân bổ ở Phân bổ chi phí chung trước khi tính giá thành.",
      "Cuối kỳ đánh giá sản phẩm dở dang, tính giá thành, nhập kho thành phẩm.",
      "Sản xuất qua nhiều công đoạn: khai quy trình ở Nhiều công đoạn, mỗi công đoạn một đối tượng tập hợp chi phí, rồi nhập sản lượng từng công đoạn để tính.",
      "Xem Thẻ tính giá thành (S37).",
    ],
    screens: [
      ["Phân bổ chi phí chung", "Chia TK 627 cho nhiều công trình, hợp đồng, công đoạn theo chi phí trực tiếp, doanh thu hoặc số nhập tay; ghi Nợ 154 / Có 627. Định phí ứng với công suất không dùng đến ghi Nợ 632."],
      ["Nhiều công đoạn", "Tính lần lượt từng công đoạn, chuyển giá thành bán thành phẩm sang công đoạn sau hoặc nhập kho. Giá thành sản phẩm cuối vẫn xem được theo khoản mục của từng công đoạn."],
      ["Giá thành sản xuất", "Một công đoạn, một lần tính cho cả tháng. Không dùng chung với màn Nhiều công đoạn trong cùng một tháng vì màn này lấy toàn bộ chi phí của tháng."],
    ],
    notes: ["Chạy tính giá xuất kho nguyên vật liệu trước khi tính giá thành, để chi phí vật liệu đã đủ giá."],
    links: [{ label: "Giá thành sản xuất", m: "costing", t: "prod" }, { label: "Nhiều công đoạn", m: "costing", t: "stage" }, { label: "Phân bổ chi phí chung", m: "costing", t: "overhead" }, { label: "Thẻ tính giá thành (S37)", m: "costing", t: "s37" }],
  },
  {
    id: "assets", group: "Nghiệp vụ hằng ngày", title: "Tài sản cố định, công cụ dụng cụ",
    summary: "Theo dõi tài sản cố định (TK 211, 213, khấu hao 214), công cụ dụng cụ và chi phí trả trước (TK 242), khấu hao và phân bổ hằng tháng.",
    steps: [
      "Ghi tăng TSCĐ: nguyên giá, ngày bắt đầu khấu hao, thời gian khấu hao, bộ phận sử dụng, tài khoản chi phí.",
      "Ghi tăng công cụ dụng cụ hoặc chi phí trả trước: số kỳ phân bổ.",
      "Hằng tháng chạy Khấu hao, phân bổ; VAB lập chứng từ ghi chi phí.",
      "Cuối kỳ Đối chiếu sổ cái; cuối năm Kiểm kê tài sản và xem Bảng theo năm.",
    ],
    notes: ["Thời gian khấu hao TSCĐ phải nằm trong khung quy định thì chi phí khấu hao mới được trừ khi tính thuế TNDN."],
    links: [{ label: "Tài sản cố định", m: "assets", t: "fixed" }, { label: "Khấu hao, phân bổ", m: "assets", t: "runs" }],
  },
  {
    id: "payroll", group: "Nghiệp vụ hằng ngày", title: "Tiền lương",
    summary: "Tính lương, bảo hiểm, thuế TNCN, hạch toán chi phí lương (TK 334, 338, 3335) và trả lương.",
    steps: [
      "Thiết lập tham số lương, hồ sơ lương của nhân viên.",
      "Chấm công, ghi tạm ứng, nghỉ dài ngày trong tháng.",
      "Lập bảng lương; VAB tính bảo hiểm và thuế TNCN.",
      "Hạch toán chi phí lương vào đúng bộ phận, rồi trả lương qua tiền mặt hoặc ngân hàng.",
    ],
    notes: ["Lương phải có hợp đồng, bảng chấm công, bảng lương có chữ ký và chứng từ chi trả để được tính vào chi phí được trừ."],
    links: [{ label: "Bảng lương", m: "payroll", t: "runs" }, { label: "Thuế TNCN", m: "payroll", t: "pit" }],
  },
  {
    id: "tax", group: "Nghiệp vụ hằng ngày", title: "Thuế",
    summary: "Lập bảng kê hóa đơn mua vào, bán ra, tổng hợp khấu trừ thuế GTGT, tờ khai 01/GTGT, thuế TNDN tạm tính và quyết toán 03/TNDN từ số liệu đã ghi sổ.",
    steps: [
      "Kiểm tra Bảng kê mua vào, Bảng kê bán ra khớp với hóa đơn trên cổng của cơ quan thuế.",
      "Xem Tổng hợp, khấu trừ GTGT.",
      "Lập tờ khai 01/GTGT, lưu và xuất tệp XML để nộp qua phần mềm của cơ quan thuế.",
      "Tạm tính thuế TNDN hằng quý; cuối năm lập quyết toán 03/TNDN.",
    ],
    notes: [
      "VAB lập tờ khai và tệp để bạn nộp; việc ký và nộp tờ khai do người đại diện của doanh nghiệp thực hiện trên hệ thống của cơ quan thuế.",
      "Khóa kỳ kế toán sau khi đã nộp tờ khai, để số liệu tờ khai và sổ sách không lệch nhau.",
    ],
    links: [{ label: "Bảng kê mua vào", m: "tax", t: "input" }, { label: "Tờ khai 01/GTGT", m: "tax", t: "gtgt" }, { label: "Quyết toán TNDN", m: "tax", t: "tndn" }],
  },
  {
    id: "general", group: "Cuối kỳ và báo cáo", title: "Tổng hợp",
    summary: "Nơi kế toán tổng hợp làm việc: chứng từ nghiệp vụ khác (PKT), Sổ nhật ký chung, Sổ cái, Bảng cân đối tài khoản, chứng từ định kỳ, số dư ban đầu, kết chuyển và khóa sổ.",
    steps: [
      "Bút toán không thuộc phân hệ nào (trích trước, phân loại lại, điều chỉnh): lập Chứng từ nghiệp vụ khác.",
      "Bút toán lặp lại mỗi kỳ (tiền thuê, phân bổ cố định): khai báo Chứng từ định kỳ để VAB lập sẵn. Khoản có hóa đơn hằng tháng thì khai thêm bên bán và thuế suất; mỗi tháng nhập số hóa đơn, VAB tự thêm dòng thuế.",
      "Nhân viên hoàn tạm ứng: vào Quyết toán tạm ứng, chọn các lần tạm ứng, nhập từng hóa đơn; phần thừa thu lại, phần thiếu chi thêm bằng một chứng từ chênh lệch.",
      "Chia chi phí chung cho phòng ban, công trình, hợp đồng: lập Bảng phân bổ chi phí theo tỷ lệ, xem Kết quả sau phân bổ.",
      "Năm đầu dùng VAB: nhập số năm trước ở Số so sánh, hồi tố để báo cáo có cột kỳ trước.",
      "Xem Sổ nhật ký chung (S03a-DN), Sổ cái (S03b-DN) và Bảng cân đối tài khoản.",
      "Cuối kỳ làm theo chủ đề Công việc cuối kỳ.",
    ],
    notes: ["Bảng cân đối tài khoản phải cân: tổng phát sinh Nợ bằng tổng phát sinh Có, tổng dư Nợ bằng tổng dư Có. Không cân thì chưa lập báo cáo tài chính.",
      "Phân bổ chi phí theo tỷ lệ chỉ dùng cho báo cáo quản trị, không ghi sổ. Chi phí đổi sau khi lập bảng thì bảng báo Cần tính lại.",
      "Điều chỉnh hồi tố chỉ dùng cho sai sót trọng yếu của năm trước: VAB ghi năm nay qua TK 4211, trình bày lại cột so sánh và lập bảng thuyết minh. Báo cáo của năm cũ giữ nguyên như đã nộp."],
    links: [{ label: "Chứng từ nghiệp vụ khác", m: "general", t: "pkt" }, { label: "Quyết toán tạm ứng", m: "general", t: "advances" }, { label: "Phân bổ chi phí", m: "general", t: "alloc" }, { label: "Số so sánh, hồi tố", m: "general", t: "compare" }, { label: "Bảng cân đối tài khoản", m: "general", t: "tb" }, { label: "Kết chuyển, khóa sổ", m: "general", t: "closing" }],
  },
  {
    id: "closing", group: "Cuối kỳ và báo cáo", title: "Công việc cuối kỳ",
    summary: "Danh sách việc kế toán trưởng kiểm tra trước khi khóa một kỳ. Làm lần lượt từ trên xuống; mỗi bước đều có màn hình trong VAB.",
    steps: [
      "Tiền: Đối chiếu ngân hàng, Kiểm kê quỹ, Tính tỷ giá xuất quỹ nếu có ngoại tệ.",
      "Mua, bán: Đối chiếu công nợ phải trả, phải thu; xử lý hóa đơn còn chờ nhập.",
      "Kho: Tính giá xuất kho, Kiểm kê, Dự phòng giảm giá, Đối chiếu kho và sổ cái.",
      "Giá thành: tính giá thành, nhập kho thành phẩm.",
      "Tài sản: Khấu hao, phân bổ; Đối chiếu sổ cái.",
      "Tiền lương: hạch toán chi phí lương, bảo hiểm.",
      "Ngoại tệ: vào Tổng hợp, Đánh giá lại ngoại tệ; lập phiếu tại ngày cuối kỳ, chọn tỷ giá và khoản mục, xem báo cáo thử rồi ghi sổ. Cần số liệu giữa kỳ thì chỉ lập báo cáo thử, không ghi sổ.",
      "Kết chuyển lãi lỗ: xem trước, rồi kết chuyển doanh thu, chi phí sang TK 911 và lãi lỗ sang TK 421 theo các cặp kết chuyển.",
      "Kiểm tra trước khi khóa kỳ, rồi Khóa sổ kỳ kế toán.",
      "Lập tờ khai thuế, Báo cáo tài chính; cuối năm Khóa sổ năm để chuyển số dư sang năm sau.",
    ],
    notes: [
      "Cặp kết chuyển xem và sửa ngay trong màn hình Kết chuyển, khóa sổ; đổi cặp chỉ có tác dụng cho lần kết chuyển sau.",
      "Mở khóa kỳ đã nộp báo cáo là việc của kế toán trưởng; ghi rõ lý do và lập lại báo cáo nếu số liệu đổi.",
    ],
    links: [{ label: "Đánh giá lại ngoại tệ", m: "general", t: "fxreval" }, { label: "Kết chuyển, khóa sổ", m: "general", t: "closing" }, { label: "Tính giá xuất kho", m: "stock", t: "costing" }, { label: "Báo cáo tài chính", m: "reports", t: "fs" }],
  },
  {
    id: "reports", group: "Cuối kỳ và báo cáo", title: "Báo cáo",
    summary: "Toàn bộ báo cáo tài chính, sổ kế toán, báo cáo quản trị và báo cáo thuế ở một chỗ. Danh sách báo cáo xếp theo nhóm; bấm tên báo cáo để mở.",
    screens: [
      ["Báo cáo tài chính", "Bảng cân đối kế toán, Kết quả kinh doanh, Lưu chuyển tiền tệ theo mẫu của chế độ đang áp dụng; Thuyết minh B09 và B09a giữa niên độ."],
      ["Sổ kế toán tổng hợp", "Sổ nhật ký chung, nhật ký đặc biệt (thu tiền, chi tiền, mua hàng, bán hàng), Sổ cái."],
      ["Sổ kế toán chi tiết", "Sổ chi tiết tài khoản S38, sổ chi tiết bán hàng S35, sổ chi phí S36, sổ thuế GTGT S61, phát sinh theo phòng ban, công trình."],
      ["Báo cáo quản trị", "Các báo cáo quản trị theo nhu cầu điều hành."],
      ["Báo cáo mua hàng", "Theo mặt hàng, nhà cung cấp, nhân viên mua hàng."],
    ],
    notes: [
      "Kiểm tra chéo trước khi ký: Tổng tài sản bằng Tổng nguồn vốn; lợi nhuận trên Kết quả kinh doanh khớp phát sinh TK 421 trong kỳ; tiền cuối kỳ trên Lưu chuyển tiền tệ khớp số dư TK 111, 112.",
      "Người ký (người lập biểu, kế toán trưởng, người đại diện, thủ quỹ, thủ kho) khai một nơi ở Thiết lập, Người ký, nơi lập.",
      "Đi sâu: trên Báo cáo tài chính bấm tên chỉ tiêu để xem chỉ tiêu lấy từ tài khoản nào, rồi bấm Xem sổ cái hoặc Xem sổ chi tiết. Trên Bảng cân đối tài khoản bấm số hiệu tài khoản. Trên các sổ bấm số chứng từ để mở chứng từ; đóng chứng từ là về đúng chỗ đang xem.",
      "Báo cáo nhớ kỳ, tài khoản, đối tượng đã chọn trên địa chỉ trang: tải lại trang hay bấm Quay lại (hoặc nút Back của trình duyệt) đều giữ bộ lọc.",
    ],
    links: [{ label: "Danh sách báo cáo", m: "reports", t: "home" }, { label: "Báo cáo tài chính", m: "reports", t: "fs" }, { label: "Báo cáo quản trị", m: "reports", t: "mgmt" }],
  },
  {
    id: "pairs", group: "Danh mục, hệ thống, AI", title: "Cặp tài khoản Nợ, Có",
    summary: "Xem và chọn tài khoản hai vế trên cửa sổ nhập, đặt mức kiểm soát cho từng cặp tài khoản và dò các chứng từ đã ghi.",
    steps: [
      "Trên chứng từ mua, bán, trả lại, giảm giá, phiếu kho, giá thành, lương, ghi giảm tài sản: xem bảng Bút toán sẽ ghi trước khi cất. Bảng này do lõi chạy thử nên giống hệt bút toán sẽ vào sổ.",
      "Đổi tài khoản ngay trên dòng hoặc ở thẻ Hạch toán. Bỏ trống thì VAB dùng tài khoản của mặt hàng, rồi đến Tài khoản ngầm định.",
      "Ô vàng có dấu ! là chỗ cần xem lại tài khoản, vẫn ghi sổ được. Một đầu số có nhiều tài khoản chi tiết mà chưa đặt ngầm định thì VAB lấy tài khoản đầu và cảnh báo. Ô bỏ trống không suy ra được thì ghi tạm vào TK chờ xử lý (Nợ 1381, Có 3381).",
      "Thuế GTGT đầu vào không được khấu trừ: chọn TK chi phí (6427, 811...) ở ô TK thuế đầu vào thì thuế ghi thành dòng Nợ riêng; hoặc tích Không KT thì thuế cộng vào TK Nợ của dòng. Cả hai cách, hóa đơn không lên bảng kê mua vào và không tính vào thuế được khấu trừ.",
      "Danh mục, Cặp tài khoản Nợ, Có: thêm, sửa quy tắc và chọn mức Cho phép, Cảnh báo tại ô, Hỏi lại khi ghi hoặc Chặn. Quy tắc có sẵn mặc định ở mức Cảnh báo tại ô.",
      "Chọn kỳ rồi dò: VAB liệt kê bút toán đã ghi trái quy tắc và dòng còn ở TK chờ xử lý để kế toán xem và sửa trên chứng từ gốc.",
    ],
    notes: [
      "Kế toán trưởng quyết định cho phép, cảnh báo hay chặn; VAB không tự chặn cặp nào. Vẫn không ghi được khi tài khoản không có hoặc là tài khoản tổng hợp, Nợ trùng Có, hoặc tài khoản theo dõi đối tượng mà chưa chọn đối tượng.",
      "Quyền Dùng tài khoản khác mặc định và quyền đặt quy tắc cấp ở Vai trò và quyền. Người không có quyền này vẫn lập chứng từ theo tài khoản mặc định.",
      "Khi sửa chứng từ làm đổi cặp tài khoản, nhật ký ghi cặp trước và cặp sau.",
    ],
    limits: ["Cảnh báo theo tính chất chỉ chạy với mặt hàng đã khai Tính chất ở thẻ mặt hàng.", "Quyền Dùng tài khoản khác mặc định chưa áp cho TK chọn ở màn tính giá thành; ai được tính giá thành thì chọn được.", "Chứng từ tạm ứng, phiếu ngân hàng và khấu trừ thuế GTGT vẫn dùng tài khoản thuế 1331, 33311 cố định."],
    links: [{ label: "Cặp tài khoản Nợ, Có", m: "catalog", t: "account_pairs" }, { label: "Vai trò và quyền", m: "system", t: "roles" }],
  },
  {
    id: "catalog", group: "Danh mục, hệ thống, AI", title: "Danh mục",
    summary: "Khai báo những thứ dùng chung cho mọi chứng từ: tài khoản, đối tượng, mặt hàng, kho, cơ cấu tổ chức, chiều phân tích, tài khoản ngân hàng, mục thu chi, tỷ giá.",
    screens: [
      ["Hệ thống tài khoản", "Theo chế độ kế toán; có thể mở tài khoản chi tiết cấp dưới."],
      ["Khách hàng, Nhà cung cấp, Nhân viên, Đối tượng khác", "Mã, tên, mã số thuế, địa chỉ; dùng cho công nợ và tạm ứng."],
      ["Vật tư hàng hóa, Kho", "Đơn vị tính, phương pháp tính giá, tài khoản kho, tài khoản giá vốn."],
      ["Phòng ban, khoản mục, công trình", "Chiều phân tích gắn trên dòng chứng từ để lập báo cáo quản trị."],
    ],
    notes: [
      "Đặt mã theo quy ước thống nhất từ đầu (ví dụ KH0001, NCC0001). Đối tượng trùng nhau làm công nợ bị tách; dùng chức năng gộp thay vì tạo mới.",
      "Ngừng theo dõi mã cũ thay vì xóa, để sổ năm trước vẫn còn tên.",
    ],
    links: [{ label: "Hệ thống tài khoản", m: "catalog", t: "accounts" }, { label: "Vật tư hàng hóa", m: "catalog", t: "items" }],
  },
  {
    id: "system", group: "Danh mục, hệ thống, AI", title: "Thiết lập",
    summary: "Thông tin doanh nghiệp, đánh số chứng từ, người dùng, vai trò và quyền, người ký báo cáo, tùy chọn kiểm soát, nhập khẩu Excel, nhật ký truy cập, sao lưu.",
    steps: [
      "Thông tin doanh nghiệp và chế độ kế toán: làm đầu tiên.",
      "Người dùng, Vai trò và quyền: phân quyền theo việc (thủ quỹ, kế toán mua hàng, kế toán tổng hợp...).",
      "Tùy chọn kiểm soát, Ký duyệt mẫu biểu: đặt các quy tắc kiểm soát khi lập, duyệt và ghi sổ chứng từ.",
      "Nhập khẩu Excel: đưa danh mục, tồn kho đầu kỳ, tài sản, chứng từ từ tệp Excel khi chuyển từ phần mềm khác sang.",
      "Sao lưu định kỳ và kiểm tra bản sao lưu đọc lại được.",
    ],
    notes: ["Tách người lập chứng từ và người duyệt, ghi sổ. Quyền mở khóa kỳ chỉ nên giao cho kế toán trưởng."],
    links: [{ label: "Người dùng", m: "system", t: "users" }, { label: "Vai trò và quyền", m: "system", t: "roles" }, { label: "Sao lưu, kiểm tra", m: "system", t: "backup" }],
  },
  {
    id: "ai", group: "Danh mục, hệ thống, AI", title: "Trợ lý AI",
    summary: "Trợ lý AI giúp đọc hóa đơn, gợi ý định khoản, soạn chứng từ nháp và trả lời câu hỏi về số liệu. Mở bằng nút Trợ lý trên thanh trên hoặc Alt+T.",
    steps: [
      "Hỏi hoặc giao việc trong khung Trợ lý ở bất kỳ màn hình nào.",
      "Chứng từ AI lập nằm ở tab Do AI lập, chờ duyệt; mở từng chứng từ, kiểm tra tài khoản, số tiền, đối tượng.",
      "Người có quyền duyệt và ghi sổ; chứng từ sai thì hủy.",
    ],
    notes: [
      "AI chỉ soạn nháp, không tự ghi sổ. Trách nhiệm số liệu vẫn là của người duyệt.",
      "Nhật ký ghi lại mọi việc AI đã làm; Cấu hình chỉ người quản trị đổi được.",
    ],
    links: [{ label: "Do AI lập, chờ duyệt", m: "ai", t: "drafts" }, { label: "Nhật ký", m: "ai", t: "logs" }],
  },
  {
    id: "shortcuts", group: "Tra cứu", title: "Phím tắt và mẹo",
    summary: "Phím tắt giúp nhập liệu nhanh như trên các phần mềm kế toán quen thuộc.",
    screens: [
      ["Ctrl+S", "Cất nháp (chứng từ tiền, nghiệp vụ khác). Chứng từ mua, bán không có nháp: Ctrl+S chỉ nhắc dùng Ctrl+Enter, không ghi sổ."],
      ["Ctrl+Enter", "Cất và ghi sổ, ở form thu, chi, báo nợ, báo có, nghiệp vụ khác, mua, bán. Phiếu kho, trả lại, giảm giá và các hộp khác: bấm nút Ghi sổ."],
      ["Ctrl+Insert", "Thêm dòng hạch toán."],
      ["Esc", "Đóng chứng từ hoặc hộp thoại."],
      ["Alt+T", "Mở, đóng khung Trợ lý AI."],
      ["Ctrl+K", "Đến ô tìm trên thanh trên: tìm chứng từ, phân hệ, bài hướng dẫn; gõ số hoặc tên tài khoản để mở Sổ cái của tài khoản đó."],
      ["Esc", "Đóng hộp thoại hoặc màn hình trên cùng."],
      ["Ô ngày", "Gõ dd/mm/yyyy, hoặc gõ tắt: 15 là ngày 15 tháng này, 1512 là 15/12 năm nay; phím + và - đổi một ngày."],
      ["Ô số tiền", "Gõ hoặc dán 1.250.000, 1,250,000 hay 1,250,000.00 đều hiểu là một triệu hai trăm năm mươi nghìn đồng."],
      ["Danh sách", "Bấm vào lưới rồi dùng mũi tên lên, xuống để chọn dòng, Enter để mở, Space để đánh dấu; bấm tiêu đề cột để sắp xếp."],
      ["Ô tìm kiếm trên thanh trên", "Gõ số chứng từ, tên chức năng hoặc báo cáo rồi Enter."],
      ["Nút dấu hỏi trên thanh trên", "Mở hướng dẫn của phân hệ đang làm."],
    ],
  },
  {
    id: "limits", group: "Tra cứu", title: "Giới hạn hiện có",
    summary: "VAB đang ở bản thử nghiệm 0.3.0-alpha. Các việc dưới đây chưa làm được trên VAB; kế toán xử lý ngoài phần mềm hoặc bằng chứng từ nghiệp vụ khác.",
    limits: [
      "VAB chỉ phục vụ ghi sổ, báo cáo tài chính, báo cáo quản trị; không phát hành hóa đơn điện tử, không nộp tờ khai thay doanh nghiệp.",
      "Mua hàng: nhận hóa đơn sau chưa làm cho chứng từ trước lô 101h, hóa đơn toàn 0% hoặc không chịu thuế; hàng đi đường chưa làm cho mặt hàng đích danh.",
      "Chưa đưa chi phí không hợp lý sang tờ khai 03/TNDN tự động.",
      "Kho: mặt hàng đích danh chưa chuyển kho trực tiếp, chưa lắp ráp, tháo dỡ, chưa gộp mã; chưa có giá bình quân chung mọi kho; số lô chưa có ở lắp ráp, kiểm kê, số dư đầu kỳ.",
    ],
  },
];

export const helpTopic = (id: string): HelpTopic | undefined => HELP_TOPICS.find((t) => t.id === id);

export const topicForModule = (m: string): string => (helpTopic(m) ? m : "start");
