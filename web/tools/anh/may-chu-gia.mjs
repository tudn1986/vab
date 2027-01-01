import http from "node:http"; import fs from "node:fs"; import path from "node:path"; import { fileURLToPath } from "node:url";
const R = process.env.SRC ?? path.join(path.dirname(fileURLToPath(import.meta.url)), "../../.."), DIST = [path.join(R, "web/dist"), path.join(R, "apps/vab-server/ui-web")].find((d) => fs.existsSync(path.join(d, "index.html")));
const N = Number(process.env.ROWS || 200), DELAY = Number(process.env.DELAY || 0), PORT = Number(process.env.PORT || 9090), MODE = process.env.MODE || "worst";
const FX = JSON.parse(fs.readFileSync(path.join(R, "web/tests/fixtures/screens.json"), "utf8"));
const acc0 = JSON.parse(fs.readFileSync(path.join(R, "crates/vab-catalog/data/tt99_accounts.json"), "utf8"));
const extra = [
  ["1121","Tiền gửi VND","112"],["11211","Tiền gửi VND - Ngân hàng TMCP Đầu tư và Phát triển Việt Nam - Chi nhánh Bắc Hà Nội","1121"],["11212","Tiền gửi VND - Vietcombank","1121"],
  ["1111","Tiền mặt VND","111"],["6427","Chi phí dịch vụ mua ngoài","642"],["64271","Chi phí dịch vụ mua ngoài - Quản lý vận hành, bảo dưỡng và vệ sinh nhà xưởng","6427"],
];
const acc = [...acc0]; for (const [code,name,parent] of extra) if (!acc.some((a) => a.code===code)) acc.push({ code,name,parent,level:code.length-2,kind:"asset",nature:"debit",is_contra:false,object_kind:null,track_fx:false });
if (MODE==="demo") {}
const accounts = acc.map((a) => ({ ...a, id: "a" + a.code, parent: a.parent ? "a" + a.parent : null, is_system: true, active: true }));
const LONGCO = MODE==="demo" ? "Công ty CP Thương mại Mẫu" : "Công ty Trách nhiệm hữu hạn Một thành viên Thương mại Dịch vụ Xuất nhập khẩu và Đầu tư Xây dựng Phát triển Hạ tầng Kỹ thuật Hoàng Long Thăng Long";
let P = [
  ["NCC-HOANGLONG-HN01", LONGCO, "supplier", "0101234567-001", "Tầng 25, tòa nhà văn phòng Keangnam Hanoi Landmark Tower, Khu E6, đường Phạm Hùng, phường Yên Hòa, thành phố Hà Nội"],
  ["KH1", "Vy", "customer", "", ""],
  ["KH-SAMSUNG", "Công ty Cổ phần Tập đoàn Đầu tư Địa ốc và Du lịch Nghỉ dưỡng Phượng Hoàng Miền Trung", "customer", "0312345678", "Số 1 đường Nguyễn Huệ, phường Sài Gòn, Thành phố Hồ Chí Minh"],
  ["NCC02", "Công ty TNHH Bình Minh", "supplier", "0202020202", "Hải Phòng"],
  ["NV001", "Nguyễn Hoàng Phương Khánh Linh", "employee", "", ""],
  ["KH-HOI-VIEN-000123", "GIÁM ĐỐC MẪU TÊN DÀI (hội viên cá nhân, thẻ trọn đời)", "customer", "", ""],
];
if (MODE==="demo") P=[["NCC01","Công ty TNHH Toro Việt Nam","supplier","0101234567","Hà Nội"],["KH01","Công ty CP An Phát","customer","0202020202","Hải Phòng"],["KH02","Công ty TNHH Hanil","customer","0312345678","TP.HCM"],["NCC02","Công ty TNHH Bình Minh","supplier","0202020203","Hải Phòng"],["NV001","Nguyễn Thị Hoa","employee","",""],["KH03","Hội viên Park","customer","",""]];
const objects = P.map(([code,name,kind,tax_code,address]) => ({ id: "o"+code, code, name, kind, tax_code, address, active: true, roles: [{role:kind,active:true}] }));
const memo = MODE==="demo" ? ["Chi tiền phân bón","Thu phí hội viên","Tạm ứng công tác","Trả lãi vay","Nộp thuế GTGT"] : ["Thanh toán tiền thuê máy cắt cỏ, bảo dưỡng hệ thống tưới và phân bón green tháng 11/2026 theo hợp đồng số 128/2025/HĐDV-HOANGLONG ngày 15/03/2025 và phụ lục 02", "Thu tiền", "Chi tạm ứng công tác phí cho nhân viên đi kiểm định máy bơm tại Đà Nẵng", "Trả nợ vay ngân hàng BIDV kỳ 11/2026, gốc và lãi", "Nộp thuế GTGT tháng 11/2026"];
const amts = MODE==="demo" ? [12500000,5000000,18500000,275000000,98765000,34500000,4500000] : [123456789012345, 500, 18500000, 2750000000, 98765432, 1234567890, 45000];
const st = ["posted","posted","draft","submitted","approved","posted","posted"];
const T = { PT:["1111","131"], PC:["331","1111"], BC:["11211","131"], BN:["331","11211"], PKT:["64271","331"] };
const rows = Array.from({ length: N }, (_, i) => {
  const t = Object.keys(T)[i%5], o = P[i%6], d = String(28-(i%28)).padStart(2,"0");
  return { id: "v"+i, voucher_type: t, voucher_no: i===0 && MODE!=="demo" ? "PC2026-HOANGLONG-0001" : `${t}2026-${String(i+1).padStart(5,"0")}`, status: st[i%7], posting_date: `2026-12-${d}`, voucher_date: `2026-12-${d}`, memo: memo[i%5], total: amts[i%7],
    debit_account: i%6===5 && MODE!=="demo" ? "64271, 1331, 6421, 6423, 6428" : T[t][0], credit_account: T[t][1], object_code: o[0], object_name: o[1], object_tax_code: o[3], created_by: "nguyenhoangphuongkhanhlinh", created_at: `2026-12-${d}T08:00:00Z`,
    trade_invoice: `1C26THL ${String(7654321-i)}`, invoice_late: i%4===1, doc_type: "domestic_stock", buyer: "NV001", buyer_name: "Nguyễn Hoàng Phương Khánh Linh", settlement: i%2?"cash":"credit", payment_method: "", goods_amount: amts[i%7], tax_amount: Math.round(amts[i%7]*.1), currency: "" };
});
const grid = (u) => { const L=+(u.searchParams.get("limit")||50), o=+(u.searchParams.get("offset")||0); let r=rows; const ty=u.searchParams.get("types")||u.searchParams.get("type"); if (ty) r=r.filter((x)=>ty.split(",").includes(x.voucher_type)); const s=u.searchParams.get("status"); const c={}; for (const x of r) c[x.status]=(c[x.status]??0)+1; if (s&&s!=="waiting") r=r.filter((x)=>x.status===s); if (s==="waiting") r=r.filter((x)=>x.status!=="posted");
  if (MODE==="empty") return { rows:[], total:0, vouchers:0, lines:0, status_counts:{}, totals:{ sums:{} } };
  const sum=r.reduce((a,x)=>a+x.total,0);
  return { rows:r.slice(o,o+L), total:r.length, vouchers:r.length, lines:r.length, status_counts:c, totals:{ posted_receipt:sum, posted_payment:sum, posted_other:0, unposted_receipt:18500000, unposted_payment:0, unposted_other:0, unposted_count:12, cancelled_count:1, sums:{ goods_amount:sum, tax_amount:Math.round(sum/10), total:Math.round(sum*1.1) } } }; };
const ledger = (u) => ({ account:u.searchParams.get("account"), from:u.searchParams.get("from"), to:u.searchParams.get("to"), open_debit:123456789012345, open_credit:0, period_debit:987654321098765, period_credit:98765432109876, close_debit:1012345678001234, close_credit:0,
  rows: MODE==="empty"?[]:rows.map((r,i)=>({ entry_no:i+1, posting_date:r.posting_date, voucher_no:r.voucher_no, voucher_id:r.id, voucher_type:r.voucher_type, voucher_date:r.voucher_date, memo:r.memo, account_code:"1111", contra_code:"64271", debit:i%2?r.total:0, credit:i%2?0:r.total })) });
const tb = () => { const rs=accounts.map((a,i)=>{ const v=amts[i%7]; return { code:a.code, name:a.name, level:a.level, open_debit:i%2?v:0, open_credit:i%2?0:v, period_debit:v*3, period_credit:v*2, close_debit:v, close_credit:0 }; }); const s=(k)=>rs.reduce((x,r)=>x+r[k],0); return { from:"2026-01-01",to:"2026-12-31",balanced:true,rows:rs,totals:Object.fromEntries(["open_debit","open_credit","period_debit","period_credit","close_debit","close_credit"].map((k)=>[k,s(k)])) }; };
const items=[["HDAI-MAYCATCO-2026","Máy cắt cỏ green ba lưỡi Toro Greensmaster TriFlex Hybrid 3420 kèm bộ dao dự phòng và phụ kiện lắp đặt","bộ"],["H1","Bút","cái"],["PHANBON-NPK-25KG","Phân bón NPK 16-16-8 bao 25 kg","bao"]].map(([code,name,unit])=>({code,name,unit,method:"average",inventory_account:"152",cogs_account:"632",active:true}));
const whs=[{code:"K1",name:"Kho vật tư bảo dưỡng khu A (dãy 1 đến dãy 18)",active:true},{code:"K2",name:"Kho phụ",active:true}];
const ap = { user_id:"u1", username:MODE==="demo"?"ketoan":"nguyenhoangphuongkhanhlinh", display_name:MODE==="demo"?"Kế toán":"Nguyễn Hoàng Phương Khánh Linh", is_admin:true, self_posting:true, data:"MAU", grants:[] };
const comp = { name:LONGCO, tax_code:"0101234567", address:P[0][4], foreign_enabled:true, functional_currency:"VND", regime:"TT99", extra:{}, vat_method:"deduction", vat_period:"month", fiscal_year_start:1, start_date:"2026-01-01", book_start:"2026-01-01" };
const voucher = (id) => { const r=rows.find((x)=>x.id===id)??rows[0]; const n=id==="v1"?1:14; return { voucher:{ id, voucher_type:r.voucher_type, voucher_no:r.voucher_no, voucher_date:r.voucher_date, posting_date:r.posting_date, memo:r.memo, object_id:"o"+r.object_code, status:r.status, version:1, created_at:r.created_at, lines:Array.from({length:n},(_,i)=>({ debit_account:"a"+T[r.voucher_type][0], credit_account:"a"+T[r.voucher_type][1], amount:{amount:amts[i%7]}, debit_object:"o"+P[i%6][0], credit_object:"o"+P[(i+1)%6][0], memo:memo[i%5], dims:{} })) }, allowed_actions:r.status==="posted"?["unpost","cancel","renumber"]:["self_post","submit","cancel"], warnings:[] }; };
const stmt = (code) => ({ code, name:"", columns:["Số cuối năm","Số đầu năm"], review_status:"draft", from:"2026-01-01", to:"2026-12-31", checks:[{name:"Tổng tài sản = Tổng nguồn vốn",ok:true}], rows:Array.from({length:60},(_,i)=>({ code:String(100+i*2), name: i%6===0?"A. TÀI SẢN NGẮN HẠN":i%6===3?"3. Phải thu theo tiến độ kế hoạch hợp đồng xây dựng và các khoản phải thu ngắn hạn khác theo thỏa thuận":"1. Tiền và các khoản tương đương tiền", level:i%6===0?1:2, values:[i%5===2?-987654321012:amts[i%7],amts[(i+2)%7]], hidden:false, formula:"" })) });
const G = {
  "/start/info":{ version:"0.3.0-alpha.3", on_server:true, lan:false, lan_urls:[], can_setup:true, restart_needed:false },
  "/data-files":[{ code:"MAU", name:LONGCO, file:"x", created_at:"2026-01-01", size_bytes:88000000, modified_at:Date.now()/1000-3600, last_backup_at:Date.now()/1000-12*86400 }],
  "/auth/me":ap, "/accounts":accounts, "/objects":objects, "/stock/items":items, "/stock/warehouses":whs, "/data-rev":{rev:1}, "/company":comp,
  "/vat-rates":[["10","Thuế suất 10%","10"],["8","Thuế suất 8%","8"],["5","Thuế suất 5%","5"],["KCT","Không chịu thuế GTGT","0"]].map(([code,name,percent])=>({code,name,percent})),
  "/view-templates":[], "/view-templates/default":{key:""}, "/currencies":[{code:"USD",name:"Đô la Mỹ",minor_units:2,active:true}], "/exchange-rates":[{date:"2026-12-01",rate:"25412"}], "/cash-items":[], "/dimensions":[], "/account-pairs/rules":[], "/settings/default-accounts":{value:"{}"}, "/catalog/ext/item":[], "/catalog/ext/object":[], "/branches":[], "/bank-accounts":FX["/bank-accounts"],
  "/reports/print-header":{ name:LONGCO, address:P[0][4], tax_code:"0101234567", signers:{ preparer_name:"Nguyễn Hoàng Phương Khánh Linh", chief_accountant_name:"Trần Thị Mai", director_name:"GIÁM ĐỐC MẪU TÊN DÀI", director_title:"Tổng Giám đốc", place:"Hà Nội" } },
  "/reports/dashboard": MODE==="empty"?{ as_of:"2026-12-25", cash:{total:0,accounts:[],negative:false}, receivable:{total:0,partners:0,top:[],opposite:0}, payable:{total:0,partners:0,top:[],opposite:0}, months:["07","08","09","10","11","12"].map((m)=>({month:"2026-"+m,revenue:0,expense:0,profit:0})), pending:{draft:0,submitted:0,approved:0} }
   :{ as_of:"2026-12-25", cash: MODE==="demo"?{ total:1850000000, accounts:[{code:"1111",balance:50000000},{code:"1121",balance:1800000000}], negative:false }:{ total:-1234567890123, accounts:[{code:"1111",balance:-2345678901},{code:"11211",balance:1232222211222},{code:"11212",balance:98765432}], negative:true }, receivable:{ total:MODE==="demo"?2450000000:123456789012345, partners:1284, top:P.slice(0,5).map((p,i)=>({code:p[0],name:p[1],amount:amts[i]})), opposite:0 }, payable:{ total:MODE==="demo"?980000000:98765432101234, partners:1, top:P.slice(0,5).map((p,i)=>({code:p[0],name:p[1],amount:amts[i+1]})), opposite:0 }, months:["07","08","09","10","11","12"].map((m,i)=>({month:"2026-"+m,revenue:(i+1)*9.1e9,expense:(6-i)*8.7e9,profit:(i+1)*9.1e9-(6-i)*8.7e9})), pending:{draft:128,submitted:14,approved:3} },
  "/branches/current":null, "/settings/vat-period":{current:"month",changes:[]}, "/settings/policies":[], "/settings/report-signers":{ preparer_name:"",chief_accountant_name:"",director_name:"",director_title:"",place:"" },
  "/periods":FX["/periods"], "/years":FX["/years"], "/vouchers/next-no":{voucher_no:"PC2026-00201"}, "/vat/offsets":[], "/tax-returns":[], "/ai/status":{enabled:false}, "/ai/skills":[], "/ai/drafts":[], "/ai/conversations":[], "/orders":[], "/users":FX["/users"], "/roles":FX["/roles"],
  "/stock/summary":items.flatMap((i)=>whs.map((w)=>({ item:i.code,item_name:i.name,unit:i.unit,warehouse:w.code,method:"average",opening_qty:"1234567.8912",opening_amount:1234567890123,in_qty:"10",in_amount:98765432,out_qty:"0",out_amount:0,closing_qty:"-12.5",closing_amount:-45000000,provisional:false,account:"152"}))),
  "/payroll/employees":FX["/payroll/employees"],"/payroll/runs":FX["/payroll/runs"],"/payroll/setting":FX["/payroll/setting"],"/assets":[],"/assets/runs":[],"/closing/preview":FX["/closing/preview"],
};
const pb = { account:"131", from:"2026-01-01", to:"2026-12-31", rows:Array.from({length:MODE==="empty"?0:40},(_,i)=>({ object_code:P[i%6][0], object_name:P[i%6][1], object_kind:P[i%6][2], opening_debit:amts[i%7], opening_credit:0, debit:amts[(i+1)%7], credit:amts[(i+2)%7], closing_debit:amts[(i+3)%7], closing_credit:0 })), total:{ object_code:"",object_name:"Cộng",object_kind:"",opening_debit:9876543210123456/10|0,opening_credit:0,debit:987654321012345,credit:123456789012345,closing_debit:987654321012345,closing_credit:0 } };
const ag = { account:"131", as_of:"2026-12-25", owed_side:"debit", labels:["Chưa đến hạn","1-30 ngày","31-60 ngày","61-90 ngày","Trên 90 ngày"], rows:P.map((p,i)=>({object_code:p[0],object_name:p[1],buckets:[0,1,2,3,4].map((k)=>amts[(i+k)%7]),open:amts[i],unapplied:0})), total:{object_code:"",object_name:"",buckets:[1,2,3,4,5].map((k)=>k*123456789012),open:987654321012345,unapplied:0} };
const inv = { direction:"input",from:"",to:"",total_base:987654321012345,total_vat:98765432101234,ledger_vat:98765432101230,difference:4,rows:rows.slice(0,60).map((r)=>({ posting_date:r.posting_date,voucher_no:r.voucher_no,voucher_id:r.id,invoice_date:r.voucher_date,form_no:"1",series:"C26THL",number:"00012345",party_tax_code:r.object_tax_code,party_name:r.object_name,vat_code:"10",base:r.goods_amount,vat:r.tax_amount })) };
const debts = { raises:rows.slice(0,8).map((r)=>({ voucher_id:r.id,voucher_no:r.voucher_no,date:r.posting_date,invoice_no:"00012345",amount:r.total,open:r.total,due_date:"2026-12-01" })), settles:[] };
const trade = (id,input) => { const r=rows.find((x)=>x.id===id)??rows[0], sale=r.voucher_type==="PT"; const ls=items.concat(items,items).slice(0,8).map((it,i)=>({ item:i===7?null:it.code, warehouse:i===7?null:"K1", qty:i===7?null:String(3+i), unit:it.unit, unit_price:String(1250000+i*5000), amount:(3+i)*(1250000+i*5000), vat_code:"10", vat_amount:null, mode:i===7?null:"stock", account:i===7?"6427":null, description:i===7?"Phí vận chuyển":it.name, dims:{department:null}, lot_no:i?"":"L2026-01", expiry:i?null:"2027-06-30" })); const net=ls.reduce((a,l)=>a+l.amount,0);
  if (input) return { date:r.posting_date, partner:P[sale?1:0][0], settlement:"credit", memo:r.memo, invoice:{form_no:"1",series:"C26THL",number:"00012345",date:r.posting_date}, lines:ls, doc_type:"domestic_stock", invoice_mode:"with" };
  return { voucher_id:id, voucher_no:r.voucher_no, kind:sale?"sale":"purchase", date:r.posting_date, partner:P[sale?1:0][0], invoice_no:"00012345", net_amount:net, vat_amount:Math.round(net/10), gross_amount:Math.round(net*1.1), settlement:"credit", stock_moves:[1,2], active:true, status:"posted", doc_type:"domestic_stock", invoice_mode:"with" }; };
const miss = new Set();
function route(m,p,u){
  if (p==="/auth/login") return { token:"t", user_id:"u1", username:ap.username, display_name:ap.display_name, is_admin:true, must_change_password:false };
  if (p==="/account-pairs/check") return [];
  if (m==="GET") {
    if (p==="/stock/summary" && u.searchParams.get("item")) return u.searchParams.get("to")==="2199-12-31"?[]:whs.map((w,i)=>({ item:u.searchParams.get("item"),item_name:"",unit:"cái",warehouse:w.code,method:"average",opening_qty:"0",opening_amount:0,in_qty:"0",in_amount:0,out_qty:"0",out_amount:0,closing_qty:String(120+i*35),closing_amount:2400000+i*700000,provisional:false,account:"152" }));
    if (p in G) return G[p];
    if (p==="/vouchers/grid"||p==="/trade/documents/grid") return grid(u);
    if (p==="/vouchers"||p==="/trade/documents") return rows.slice(0,50);
    let x; if ((x=/^\/vouchers\/(v\d+)$/.exec(p))) return voucher(x[1]);
    if ((x=/^\/trade\/documents\/(v\d+)(\/input)?$/.exec(p))) return trade(x[1],!!x[2]);
    if (p==="/reports/notes-b09/text") return { year:+(u.searchParams.get("year")||2026), saved:1, total:3, review:"draft", items:[{code:"I",level:1,title:"Đặc điểm hoạt động",kind:"heading",text:"",suggestion:"",status:"",updated_by:"",updated_at:""},...["I.1","I.2","I.3"].map((c,i)=>({code:c,level:2,title:["Hình thức sở hữu vốn","Lĩnh vực kinh doanh","Ngành nghề kinh doanh"][i],kind:"text",text:i?"":"Công ty cổ phần",suggestion:"Gợi ý",status:"",updated_by:"",updated_at:""}))] };
    if (p==="/reports/notes-b09") return { from:"",to:"",review:"",tables:[],warnings:[] };
    if (/\/cash-item$/.test(p)) return {item:""};
    if (/\/history$/.test(p)) return [];
    if (p==="/reports/ledger"||p==="/reports/cash-book") return ledger(u);
    if (p==="/reports/journal") { const l=ledger(u); return { ...l, total_debit:l.period_debit, total_credit:l.period_debit }; }
    if (p==="/reports/trial-balance") return tb();
    if (p==="/reports/partner-balances" && u.searchParams.get("to")==="2199-12-31") { const c=u.searchParams.get("account"), z={"331":[0,48500000],"131":[12000000,0]}[c]; return { ...pb, account:c, rows:z?[{ object_code:"NCC02", object_name:"", object_kind:"supplier", opening_debit:z[0], opening_credit:z[1], debit:0, credit:0, closing_debit:z[0], closing_credit:z[1] }]:[] }; }
    if (p==="/reports/partner-balances") return pb;
    if (p==="/reports/partner-aging") return ag;
    if (p==="/reports/vat/invoices") return inv;
    if (p==="/partners/open-docs") return debts;
    if ((x=/^\/reports\/statements\/(.+)$/.exec(p))) return stmt(x[1]);
    if (FX[p]) return FX[p];
  }
  return undefined;
}
http.createServer((q,s)=>{ const u=new URL(q.url,"http://x");
  if (u.pathname==="/__miss") { s.end([...miss].join("\n")); return; }
  if (u.pathname==="/vab-web/config.json") { s.end('{"allow_setup":true}'); return; }
  if (u.pathname.startsWith("/api/v1")) { const p=u.pathname.slice(7); q.resume(); q.on("end",()=>setTimeout(()=>{ const r=route(q.method,p,u); if (r===undefined) { miss.add(q.method+" "+p+u.search); s.writeHead(404,{"content-type":"application/json"}); s.end(JSON.stringify({code:"not_found",message_vi:"Dữ liệu giả chưa có "+p})); } else { s.writeHead(200,{"content-type":"application/json"}); s.end(JSON.stringify(r)); } },DELAY)); return; }
  let f=path.join(DIST,path.normalize(u.pathname)); if (!f.startsWith(DIST)||!fs.existsSync(f)||fs.statSync(f).isDirectory()) f=path.join(DIST,"index.html");
  s.writeHead(200,{"content-type":{".html":"text/html; charset=utf-8",".js":"text/javascript",".css":"text/css",".svg":"image/svg+xml"}[path.extname(f)]??"application/octet-stream"}); fs.createReadStream(f).pipe(s);
}).listen(PORT,"127.0.0.1",()=>console.log("ok "+PORT));
