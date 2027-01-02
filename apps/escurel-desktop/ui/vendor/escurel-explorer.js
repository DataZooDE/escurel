import{a as g,b as B,c as o,d as we,e as xr,f as c,g as L,h as N,i as Ft,j as xi,k as w,l as v,n as yi,o as ft,p as ki,q as Je,r as Be,s as Bt,t as Ze,u as et,v as zt,w as wi,x as $i,y as ee,z as ce}from"./chunk-CJDXP4IM.js";var _i=["list_skills","list_instances","search","resolve","expand","export_page","neighbours","update_page","delete_page","ingest_upload","provenance_ancestry","capture_event","list_inbox","assign_event","dismiss_event","list_drafts","diff_draft","promote_draft","discard_draft"],Qs=["fetch_blob","validate","list_events","query_instance"],Ys=[..._i,...Qs],Xs=new Set(_i),Js=new Set(Ys);function Ot(r,i){return i==="personal"?r.filter(e=>Xs.has(e.name)):i==="knowledge"?r.filter(e=>Js.has(e.name)):[...r]}var md=3,vd=4096,bd=300,Nt="This link needs a newer version of Escurel.",Ri="This link is for pairing a phone. Scan it with the Escurel mobile app.",Ii="This link is for Escurel Desktop. Confirm the host below to sign in.";var Zs=new TextDecoder("utf-8",{fatal:!0}),kr=new TextEncoder;function z(r,i){return{ok:!1,error:{kind:r,message:i}}}function it(r){for(let i=0;i<r.length;i++){let e=r.charCodeAt(i);if(e<=31||e===127||e>=128&&e<=159)return!0}return!1}function Si(r){return r>=48&&r<=57?r-48:r>=97&&r<=102?r-97+10:r>=65&&r<=70?r-65+10:-1}function tt(r){let i=[];for(let t=0;t<r.length;t++){let n=r.charCodeAt(t);if(n===37){if(t+2>=r.length)return{ok:!1,error:{kind:"invalid_format",message:"Invalid pairing link: truncated percent-escape"}};let s=Si(r.charCodeAt(t+1)),a=Si(r.charCodeAt(t+2));if(s<0||a<0)return{ok:!1,error:{kind:"invalid_format",message:"Invalid pairing link: invalid percent-escape"}};i.push(s<<4|a),t+=2}else if(n>=55296&&n<=56319){if(t+1>=r.length)return{ok:!1,error:{kind:"invalid_format",message:"Invalid pairing link: lone UTF-16 surrogate"}};let s=r.charCodeAt(t+1);if(s<56320||s>57343)return{ok:!1,error:{kind:"invalid_format",message:"Invalid pairing link: lone UTF-16 surrogate"}};let a=kr.encode(r.slice(t,t+2));for(let l of a)i.push(l);t+=1}else{if(n>=56320&&n<=57343)return{ok:!1,error:{kind:"invalid_format",message:"Invalid pairing link: lone UTF-16 surrogate"}};if(n>127){let s=kr.encode(r[t]??"");for(let a of s)i.push(a)}else i.push(n)}}let e;try{e=Zs.decode(new Uint8Array(i))}catch{return{ok:!1,error:{kind:"invalid_format",message:"Invalid pairing link: parameter is not valid UTF-8"}}}return it(e)?{ok:!1,error:{kind:"control_character",message:"Invalid pairing link: control characters are forbidden"}}:{ok:!0,value:e}}function yr(r){let i=0,e=r.length;for(;i<e&&r.charCodeAt(i)===32;)i++;for(;e>i&&r.charCodeAt(e-1)===32;)e--;return r.slice(i,e)}var eo=[['"','"'],["'","'"],["`","`"],["<",">"],["(",")"],["[","]"],["\xAB","\xBB"],["\u201C","\u201D"],["\u2018","\u2019"]],to=new Set(['"',"'","`",">",")","]","\xBB","\u201D","\u2019"]);function Ti(r){if(r.length<2)return null;let i=r[0],e=r[r.length-1];for(let[t,n]of eo)if(i===t&&e===n)return r.slice(1,r.length-1);return null}function ro(r){let i=r.indexOf("#"),e=i>=0?i:r.indexOf("?");if(e<0)return!0;let t=r.slice(e+1),n=t.lastIndexOf("&"),s=n>=0?t.slice(n+1):t,a=s.indexOf("=");if(a<0)return!0;let l=s.slice(0,a),d=tt(l),p=d.ok?d.value:l;return p===""||p==="c"||p==="k"||p==="ok"||p==="code"||p==="secret"||p==="root"||p==="token"}function rt(r){if(it(r))return{ok:!1,error:{kind:"control_character",message:"Invalid pairing link: control characters are forbidden"}};let i=yr(r);for(;;){let e=Ti(i);if(e!==null){i=yr(e);continue}if(i.length>0){let t=i[i.length-1];if(t==="."||t===","||t===";"||t==="!"){let n=i.slice(0,i.length-1);if(t==="."&&n.endsWith("."))break;let s=n.length>0?n[n.length-1]:"";if(to.has(s)&&Ti(n)!==null){i=yr(n);continue}ro(n)||(i=n);break}}break}return{ok:!0,value:i}}function qe(r){return r>=48&&r<=57}function $r(r){return r>=97&&r<=122}function io(r){return r>=65&&r<=90}function _r(r){return qe(r)||$r(r)||io(r)}function Mi(r){return qe(r)||r>=97&&r<=102||r>=65&&r<=70}function Pi(r){let i=r.split(".");if(i.length!==4)return!1;for(let e of i){if(e.length===0||e.length>3||e.length>1&&e.charCodeAt(0)===48)return!1;let t=0;for(let n=0;n<e.length;n++){let s=e.charCodeAt(n);if(!qe(s))return!1;t=t*10+(s-48)}if(t>255)return!1}return!0}function Ai(r){if(r.length===0||r.length>45||r.includes("%"))return!1;let i=r.indexOf("::");if(i>=0&&r.indexOf("::",i+2)>=0)return!1;let e=(l,d)=>{if(l.length===0)return 0;if(l.startsWith(":")||l.endsWith(":"))return-1;let p=l.split(":"),h=0;for(let u=0;u<p.length;u++){let f=p[u];if(f.length===0)return-1;if(u===p.length-1&&d&&f.includes(".")){if(!Pi(f))return-1;h+=2;break}if(f.length>4)return-1;for(let m=0;m<f.length;m++)if(!Mi(f.charCodeAt(m)))return-1;h++}return h};if(i<0)return e(r,!0)===8;let t=r.slice(0,i),n=r.slice(i+2),s=e(t,!1),a=e(n,!0);return s<0||a<0?!1:s+a<8}function Di(r){if(r.length===0||r.length>253||r.startsWith(".")||r.endsWith("."))return!1;let i=r.split("."),e=!0;for(let t of i){if(t.length===0||t.length>63||t.startsWith("-")||t.endsWith("-"))return!1;let n=!0;for(let s=0;s<t.length;s++){let a=t.charCodeAt(s);if(!($r(a)||qe(a)||a===45))return!1;qe(a)||(n=!1)}n||(e=!1)}return e?Pi(r):!0}function Vt(r){if(r.length===0||r.length>5||r.charCodeAt(0)===48)return null;let i=0;for(let e=0;e<r.length;e++){let t=r.charCodeAt(e);if(!qe(t))return null;i=i*10+(t-48)}return i<1||i>65535?null:i}function no(r){if(r.length!==43)return!1;for(let t=0;t<43;t++){let n=r.charCodeAt(t);if(!(_r(n)||n===45||n===95))return!1}let i=r.charCodeAt(42),e=-1;return i>=65&&i<=90?e=i-65:i>=97&&i<=122?e=i-97+26:i>=48&&i<=57?e=i-48+52:i===45?e=62:i===95&&(e=63),e<0?!1:(e&3)===0}function so(r){if(r.length!==64)return!1;for(let i=0;i<64;i++)if(!Mi(r.charCodeAt(i)))return!1;return!0}function Ei(r){return r===32||r===9||r===10||r===13||r===160||r===5760||r>=8192&&r<=8202||r===8239||r===8287||r===12288}function oo(r){let i=[];for(let s of r){let a=s.codePointAt(0);a===173||a===1564||a>=8203&&a<=8207||a>=8232&&a<=8238||a>=8288&&a<=8292||a>=8294&&a<=8297||a===65279||i.push(s)}let e=0,t=i.length;for(;e<t&&Ei(i[e].codePointAt(0));)e++;for(;t>e&&Ei(i[t-1].codePointAt(0));)t--;if(e>=t)return null;let n=i.slice(e,Math.min(t,e+64)).join("");return n.length>0?n:null}function ao(r){if(r.length===0||r.length>128)return!1;for(let i=0;i<r.length;i++){let e=r.charCodeAt(i);if(!(_r(e)||e===46||e===95||e===45||e===58))return!1}return!0}function lo(r){if(r.length===0||r.length>64)return!1;for(let i=0;i<r.length;i++){let e=r.charCodeAt(i);if(!(_r(e)||e===45||e===95))return!1}return!0}function co(r){if(r.length===0||r.length>512)return!1;for(let i=0;i<r.length;i++){let e=r.charCodeAt(i);if(e<33||e>126||e===124)return!1}return!0}function uo(r){if(r.length===0||r.length>64)return!1;for(let i=0;i<r.length;i++){let e=r.charCodeAt(i);if(!($r(e)||qe(e)||e===46||e===45||e===95))return!1}return!0}function Li(r,i={}){if(typeof r!="string")return z("invalid_format","Invalid pairing link: empty input");let e=rt(r);if(!e.ok)return{ok:!1,error:e.error};let t=e.value;if(t.length===0)return z("invalid_format","Invalid pairing link: empty input");if(kr.encode(t).byteLength>4096)return z("invalid_format","Invalid pairing link: exceeds maximum allowed length (4096 bytes)");let n=t.indexOf("://");if(n<0)return z("invalid_format","Invalid pairing link: missing URL scheme");let s=t.slice(0,n).toLowerCase();if(s!=="https"&&s!=="http")return z("insecure_scheme","Invalid pairing link: https:// is required");let a=t.slice(n+3),l=a.indexOf("#");if(l<0)return z("invalid_format","Invalid pairing link: missing fragment (#v=3&...)");let d=a.slice(0,l),p=a.slice(l+1);if(p.length===0||p.includes("#"))return z("invalid_format","Invalid pairing link: malformed fragment");if(d.includes("\\"))return z("invalid_format","Invalid pairing link: backslash is forbidden");if(d.includes("?"))return z("invalid_format","Invalid pairing link: query string is forbidden on /pair");let h=d.indexOf("/");if(h<0||d.slice(h+1)!=="pair")return z("invalid_format","Invalid pairing link: path must be exact /pair");let u=d.slice(0,h);if(u.length===0)return z("invalid_authority","Invalid pairing link: missing host");if(u.includes("@"))return z("invalid_authority","Invalid pairing link: userinfo is forbidden");for(let V=0;V<u.length;V++){let $=u.charCodeAt(V);if($<=32||$>=127)return z("invalid_authority","Invalid pairing link: host must use ASCII or punycode")}let f,m=null;if(u.startsWith("[")){let V=u.indexOf("]");if(V<0)return z("invalid_authority","Invalid pairing link: malformed IPv6 host");let $=u.slice(1,V);if(!Ai($))return z("invalid_authority","Invalid pairing link: invalid IPv6 literal");let R=u.slice(V+1);if(R.length>0){if(!R.startsWith(":"))return z("invalid_authority","Invalid pairing link: malformed authority after IPv6 host");let P=Vt(R.slice(1));if(P===null)return z("invalid_authority","Invalid pairing link: invalid port number");m=P}f=`[${$.toLowerCase()}]`}else{if(u.includes("[")||u.includes("]"))return z("invalid_authority","Invalid pairing link: invalid brackets in host");let V=u.indexOf(":"),$=u;if(V>=0){$=u.slice(0,V);let R=u.slice(V+1);if(R.includes(":"))return z("invalid_authority","Invalid pairing link: IPv6 host must be enclosed in brackets");let P=Vt(R);if(P===null)return z("invalid_authority","Invalid pairing link: invalid port number");m=P}if(f=$.toLowerCase(),!Di(f))return z("invalid_authority","Invalid pairing link: malformed host")}let k=m!==null&&m!==(s==="https"?443:80)?m:null;if(s==="http"&&!(i.allowInsecureLocalDev===!0&&f==="127.0.0.1"))return z("insecure_scheme","Invalid pairing link: https:// is required");let y=new Map,b=p.split("&");for(let V of b){if(V.length===0)return z("invalid_format","Invalid pairing link: empty fragment parameter");let $=V.indexOf("=");if($<=0)return z("invalid_format","Invalid pairing link: malformed fragment parameter");let R=tt(V.slice(0,$));if(!R.ok)return{ok:!1,error:R.error};let P=tt(V.slice($+1));if(!P.ok)return{ok:!1,error:P.error};if(y.has(R.value))return z("duplicate_key",`Invalid pairing link: duplicate parameter '${R.value}'`);y.set(R.value,P.value)}if(y.has("token"))return z("legacy_bearer_token","Permanent bearer token pairing links are rejected; generate a fresh single-use pairing link.");let _=y.get("v");if(_===void 0)return z("missing_required","Invalid pairing link: missing required 'v' parameter");if(!/^[1-9][0-9]*$/.test(_))return z("invalid_format","Invalid pairing link: 'v' must be a positive integer");if(_!=="3")return z("unsupported_version",Nt);let E=y.get("purpose");if(E===void 0)return z("missing_required","Invalid pairing link: missing required 'purpose' parameter");if(!uo(E))return z("invalid_format","Invalid pairing link: malformed 'purpose' parameter");let I;if(E==="escurel.node")I="escurel.node";else if(E==="escurel.companion")I="escurel.companion";else return z("unsupported_purpose",Nt);let C=I==="escurel.node"?new Set(["v","purpose","id","c","k","exp","ws","name"]):new Set(["v","purpose","id","c","ok","exp","ws","name"]);for(let V of y.keys())if(!C.has(V))return z("unknown_parameter",`Invalid pairing link: unknown parameter '${V}'`);let A=y.get("id");if(A===void 0)return z("missing_required","Invalid pairing link: missing required 'id' parameter");if(!ao(A))return z("invalid_format","Invalid pairing link: malformed 'id' parameter");let H=y.get("c");if(H===void 0)return z("missing_required","Invalid pairing link: missing required 'c' parameter");if(!co(H))return z("invalid_format","Invalid pairing link: malformed 'c' parameter");let D=null,G=null;if(I==="escurel.node"){let V=y.get("k");if(V===void 0)return z("missing_required","Invalid pairing link: missing required 'k' trust key pin");if(!no(V))return z("invalid_pin","Invalid pairing link: malformed 'k' trust key pin");D=V}else{let V=y.get("ok");if(V===void 0)return z("missing_required","Invalid pairing link: missing required 'ok' owner-key pin");if(!so(V))return z("invalid_pin","Invalid pairing link: malformed 'ok' owner-key pin");G=V.toLowerCase()}let W=y.get("exp");if(W===void 0)return z("missing_required","Invalid pairing link: missing required 'exp' parameter");if(!/^[1-9][0-9]{0,15}$/.test(W))return z("invalid_format","Invalid pairing link: 'exp' must be a positive Unix timestamp");let X=Number(W);if(!Number.isSafeInteger(X)||X<=0||X>9007199254740991)return z("invalid_format","Invalid pairing link: 'exp' out of range");let re=null;if(y.has("ws")){let V=y.get("ws");if(!lo(V))return z("invalid_format","Invalid pairing link: malformed 'ws' workspace parameter");re=V}let se=y.has("name")?oo(y.get("name")):null,be=k!==null?`${f}:${k}`:f,J=`${s}://${be}`;return{ok:!0,value:{version:3,purpose:I,origin:J,host:f,port:k,displayHost:be,id:A,code:H,gatewayKeyPin:D,ownerKeyPin:G,exp:X,workspace:re,name:se}}}function xd(r,i,e=300){return i>r+e}function po(r){if(typeof r!="string"||it(r))return null;let i=r.trim();if(!i||i.includes("\\")||i.includes("?")||i.includes("#"))return null;let e=i.indexOf("://");if(e<0||i.slice(0,e).toLowerCase()!=="https")return null;let t=i.slice(e+3),n=t.indexOf("/");if(n>=0&&t.slice(n)!=="/")return null;let s=n>=0?t.slice(0,n):t;if(!s||s.includes("@"))return null;for(let p=0;p<s.length;p++){let h=s.charCodeAt(p);if(h<=32||h>=127)return null}let a,l=null;if(s.startsWith("[")){let p=s.indexOf("]");if(p<0)return null;let h=s.slice(1,p);if(!Ai(h))return null;let u=s.slice(p+1);if(u.length>0){if(!u.startsWith(":"))return null;let f=Vt(u.slice(1));if(f===null)return null;l=f===443?null:f}a=`[${h.toLowerCase()}]`}else{if(s.includes("[")||s.includes("]"))return null;let p=s.indexOf(":"),h=s;if(p>=0){h=s.slice(0,p);let u=s.slice(p+1);if(u.includes(":"))return null;let f=Vt(u);if(f===null)return null;l=f===443?null:f}if(a=h.toLowerCase(),!Di(a))return null}let d=l!==null?`${a}:${l}`:a;return{origin:`https://${d}`,displayHost:d}}function Fi(r){return po(r)}function Bi(r){return r.replace(/[A-Z]/g,i=>String.fromCharCode(i.charCodeAt(0)+32))}function wr(r,i){for(let e of r.split("&")){if(!e)continue;let t=e.indexOf("="),n=t>=0?e.slice(0,t):e,s=tt(n);if(s.ok&&s.value===i){let a=t>=0?e.slice(t+1):"",l=tt(a);return l.ok?l.value:null}}return null}function zi(r,i){for(let e of r.split("&")){if(!e)continue;let t=e.indexOf("="),n=t>=0?e.slice(0,t):e,s=tt(n);if(s.ok&&Bi(s.value)===i)return!0}return!1}function Ci(r){if(typeof r!="string")return!1;let i=rt(r);if(!i.ok)return!1;let e=i.value;if(!e||/\s/.test(e)||it(e))return!1;let t=e.toLowerCase();if(t.startsWith("escurel://pair?")||t.startsWith("escurel://pair/?")||t.startsWith("escurel-pair://")||t.startsWith("epl-pair://"))return!0;let n=null;if(t.startsWith("https://")?n=t.slice(8):t.startsWith("http://")&&(n=t.slice(7)),n!==null){let s=n.indexOf("#");if(s>0&&s<n.length-1){let a=n.slice(0,s),l=a.indexOf("?"),d=l>=0?a.slice(0,l):a,p=d.indexOf("/");if(p>0){let h=d.slice(p+1);if(h==="pair"||h==="pair/")return!0}}}return!1}var ho=["https://","http://","escurel://pair?","escurel://pair/?","escurel-pair://","epl-pair://"],go=new Set(['"',"'","`","<",">","\u201C","\u201D","\u2018","\u2019","\xAB","\xBB"]);function yd(r){if(typeof r!="string"||!r.trim())return null;if(Ci(r)){let n=rt(r);return n.ok?n.value:null}let i=Bi(r),e=[];for(let n of ho){let s=0;for(;;){let a=i.indexOf(n,s);if(a<0)break;e.push(a),s=a+n.length}}e.sort((n,s)=>n-s);let t=-1;for(let n of e){if(n===t)continue;t=n;let s=r.length,a=0,l=0;for(let h=n;h<r.length;h++){let u=r[h],f=u.charCodeAt(0);if(/\s/.test(u)||f<=31||f===127||f>=128&&f<=159||go.has(u)){s=h;break}if(u==="[")a++;else if(u==="]"){if(a===0){s=h;break}a--}else if(u==="(")l++;else if(u===")"){if(l===0){s=h;break}l--}}let d=r.slice(n,s),p=rt(d);if(p.ok&&Ci(p.value))return p.value}return null}function kd(r,i={}){if(typeof r!="string")return{kind:"empty",error:"Paste a pairing link first."};if(it(r))return{kind:"invalid",error:"That doesn't look like an Escurel pairing link. Scan the code from Escurel Desktop, or go back and tap Sign in."};let e=rt(r);if(!e.ok)return{kind:"invalid",error:e.error.message};let t=e.value;if(!t)return{kind:"empty",error:"Paste a pairing link first."};let n=t.toLowerCase();if(n.startsWith("escurel://pair?")||n.startsWith("escurel://pair/?")){let s=t.indexOf("?"),a=t.slice(s+1);return zi(a,"token")?{kind:"invalid",error:"Permanent bearer token pairing links are rejected; generate a fresh single-use QR code on your desktop."}:{kind:"desktop_qr",uri:t}}if(n.startsWith("escurel-pair://")||n.startsWith("epl-pair://")){let s=null,a=t.indexOf("?");if(a>=0){let l=t.indexOf("#",a),d=l>=0?t.slice(a+1,l):t.slice(a+1),p=wr(d,"origin")??wr(d,"url")??"";s=Fi(p)}return{kind:"gateway_desktop_link",origin:s?.origin??null,displayHost:s?.displayHost??null,message:Ii}}if(n.startsWith("https://")||n.startsWith("http://")){let s=Li(t,i);if(!s.ok)return s.error.kind==="unsupported_version"||s.error.kind==="unsupported_purpose"?{kind:"unsupported",message:Nt}:{kind:"invalid",error:s.error.message};let a=s.value;return a.purpose==="escurel.node"?{kind:"gateway_desktop_link",origin:a.origin,displayHost:a.displayHost,message:Ii}:{kind:"companion_v3",uri:t,origin:a.origin,host:a.host,port:a.port,displayHost:a.displayHost,id:a.id,ownerKeyPin:a.ownerKeyPin,exp:a.exp,workspace:a.workspace,name:a.name}}return{kind:"invalid",error:"That doesn't look like an Escurel pairing link. Scan the code from Escurel Desktop, or go back and tap Sign in."}}function wd(r,i={}){if(typeof r!="string")return{kind:"empty",error:"Paste a pairing link from your gateway Console first."};if(it(r))return{kind:"invalid",error:"Invalid pairing link: control characters are forbidden"};let e=rt(r);if(!e.ok)return{kind:"invalid",error:e.error.message};let t=e.value;if(!t)return{kind:"empty",error:"Paste a pairing link from your gateway Console first."};let n=t.toLowerCase();if(n.startsWith("escurel://pair?")||n.startsWith("escurel://pair/?"))return{kind:"companion_refusal",message:Ri};if(n.startsWith("escurel-pair://v2?")||n.startsWith("epl-pair://v2?")){let s=t.indexOf("?"),a=t.slice(s+1);if(zi(a,"token"))return{kind:"invalid",error:"Permanent bearer token pairing links are rejected; generate a fresh single-use pairing link."};let l=wr(a,"origin")??"",d=Fi(l);return{kind:"node_legacy_v2",uri:t,origin:d?.origin??null,displayHost:d?.displayHost??null}}if(n.startsWith("https://")||n.startsWith("http://")){let s=Li(t,i);if(!s.ok)return s.error.kind==="unsupported_version"||s.error.kind==="unsupported_purpose"?{kind:"unsupported",message:Nt}:{kind:"invalid",error:s.error.message};let a=s.value;return a.purpose==="escurel.companion"?{kind:"companion_refusal",message:Ri}:{kind:"node_v3",uri:t,origin:a.origin,host:a.host,port:a.port,displayHost:a.displayHost,id:a.id,gatewayKeyPin:a.gatewayKeyPin,exp:a.exp,workspace:a.workspace,name:a.name}}return{kind:"invalid",error:"That does not look like a valid Escurel Desktop pairing link."}}function fo(r){let i=r.provenance?.conversation;if(typeof i!="string")return;let e=i.trim();return e||void 0}function mo(r){if(!r)return Number.NEGATIVE_INFINITY;let i=Date.parse(r);return Number.isNaN(i)?Number.NEGATIVE_INFINITY:i}function mt(r){if(r.length===0)return[];let i=new Map,e=0;for(let n of r){let s=fo(n),a=s?`conv:${s}`:n.event_id,l=i.get(a);l?l.events.push(n):i.set(a,{...s?{conversationId:s}:{},events:[n],order:e++})}let t=[];for(let[n,s]of i){let a=s.events.map((h,u)=>({ev:h,ms:mo(h.at),idx:u})).sort((h,u)=>h.ms!==u.ms?u.ms-h.ms:h.idx-u.idx),l=a.map(h=>h.ev),d=a.find(h=>h.ev.at)?.ev??null,p=l.find(h=>typeof h.title=="string"&&h.title.trim())?.title?.trim()??l[0].event_id;t.push({group:{key:n,...s.conversationId?{conversationId:s.conversationId}:{},eventIds:l.map(h=>h.event_id),events:l,count:l.length,latestTimestamp:d?.at??null,representativeTitle:p},sortMs:a[0]?.ms??Number.NEGATIVE_INFINITY,order:s.order})}return t.sort((n,s)=>n.sortMs!==s.sortMs?s.sortMs-n.sortMs:n.order-s.order),t.map(n=>n.group)}function vo(r,i){return i&&(r===9||r===10)?!1:r<=31||r>=127&&r<=159||r>=8203&&r<=8207||r>=8234&&r<=8238||r>=8288&&r<=8292||r>=8294&&r<=8297||r===65279}function Rr(r,i){let e="";for(let t of r)vo(t.codePointAt(0),i)||(e+=t);return e}function M(r,i=400){r.length>i*8&&(r=r.slice(0,i*8));let e=Rr(r.replace(/[\t\n\r]+/g," "),!1).replace(/\s+/g," ").trim(),t=[...e];return t.length<=i?e:`${t.slice(0,i-1).join("")}\u2026`}function he(r,i=4e3){r.length>i*4&&(r=r.slice(0,i*4));let e=[...Rr(r.replace(/\r\n?/g,`
`),!0)];return e.length<=i?e.join(""):e.slice(0,i).join("")}function Oi(r,i=400){return[...Rr(r.length>i*4?r.slice(0,i*4):r,!1)].slice(0,i).join("")}function je(r){return r.split("/").pop().replace(/\.md$/,"")}function q(r,i){let e=je(r);if(i)return M(e.startsWith(`${i}__`)?e.slice(i.length+2):e,160);let t=e.indexOf("__");return M(t>=0?e.slice(t+2):e,160)}function nt(r){let i=/(?:^|\/)instances\/(.+)$/.exec(r);if(!i)return;let e=i[1],t=e.indexOf("/");if(t>0)return e.slice(0,t);let n=e.replace(/\.md$/,""),s=n.indexOf("__");return s>0?n.slice(0,s):void 0}var Ht=["low","medium","high","max"],bo=/^[A-Za-z0-9._:/@-]{1,128}$/,xo=new Set(["echo","muse","delegate"]),yo={claude:["opus","sonnet","haiku"],"claude-code":["opus","sonnet","haiku"],codex:["gpt-5.4","gpt-5.3-codex","o3"],gemini:["gemini-3-pro-preview","gemini-2.5-pro","gemini-2.5-flash"],"gemini-vertex":["gemini-3-pro-preview","gemini-2.5-pro","gemini-2.5-flash"],agy:["opus","sonnet","gemini-2.5-pro"],"openai-compatible":["gpt-5","qwen3-coder-plus"],alibaba:["qwen3-coder-plus","qwen3-max"],hetzner:["gpt-5","qwen3-coder-plus"]};function ko(r){let i="";for(let t of r){let n=t.toLowerCase();n>="a"&&n<="z"||n>="0"&&n<="9"?i+=n:i.endsWith("-")||(i+="-")}return i.replace(/^-+|-+$/g,"")||"runner"}function Ue(r,i){let e=i?.find(t=>t.startsWith("runner:")&&t.length>7);return e||`runner:${ko(r).slice(0,57)}`}function wo(r){let i=r.trim().toLowerCase();return i.startsWith("runner:")||i.startsWith("ledger:")||i.startsWith("escurel:")}function Vi(r){return(r??[]).map(i=>i.trim()).filter(i=>i.length>0&&!wo(i))}function bt(r){return r.display_name?.trim()||r.runner_id}function Tr(r){switch((r??"").toLowerCase()){case"low":return"Low";case"medium":return"Medium";case"high":return"High";case"max":return"Max";default:return"Default"}}function $o(r,i=Date.now()){let e=typeof r.age_s=="number"&&Number.isFinite(r.age_s)?r.age_s:void 0;if(e===void 0&&r.last_seen){let s=Date.parse(r.last_seen);Number.isNaN(s)||(e=Math.max(0,Math.floor((i-s)/1e3)))}if(e===void 0||e<0)return"";if(e<60)return`${Math.max(1,Math.floor(e))}s ago`;let t=Math.floor(e/60);if(t<60)return`${t}m ago`;let n=Math.floor(t/60);return n<24?`${n}h ago`:`${Math.floor(n/24)}d ago`}function Ir(r){let i=(r??"").trim().toLowerCase();if(!i)return["opus","sonnet","gpt-5.4","gemini-2.5-pro"];let e=yo[i];return e?[...e]:[]}function vt(r){return(r.harnesses??[]).filter(i=>i.available!==!1&&!!i.name?.trim())}function Wt(r){let i=vt(r),e=r.default_harness?.trim();return e&&i.some(t=>t.name===e)?e:i[0]?.name??e??r.harnesses?.[0]?.name}function qt(r,i){if(!(!r||!i))return(r.harnesses??[]).find(e=>e.name===i)}function Hi(r,i){return(r.labels??[]).includes(i)?!0:i.startsWith("runner:")?Ue(r.runner_id,r.labels)===i:!1}function Ni(r,i){if(!r||r.invalid)return!1;if((r.labels??[]).map(n=>n.trim()).filter(Boolean).some(n=>Hi(i,n)))return!0;let t=r.harness?.trim();if(t){let n=vt(i).map(a=>a.name),s=Wt(i);if(n.includes(t)&&s!==t)return!0}return!1}function _o(r,i,e){let t=e.filter(n=>!Hi(r,n));if(t.length>0)return{compatible:!1,reason:`missing ${t.join(", ")}`};if(i){let n=(r.harnesses??[]).find(s=>s.name===i);if(!n)return{compatible:!1,reason:`no ${i}`};if(n.available===!1){let s=(n.probe_error??"").toLowerCase();return s.includes("login")||s.includes("auth")?{compatible:!1,reason:`${i} login required`}:{compatible:!1,reason:`${i} unavailable`}}}return{compatible:!0}}function Ro(r,i,e,t){let n=t?.trim();if(n&&!bo.test(n))return{mode:"combobox",options:Ir(e),invalidReason:"Model names may only contain letters, digits, and . _ : / @ - (max 128 chars)"};let s=r??(i.length===1?i[0]:void 0),a=s?.allowed_models;if(Array.isArray(a)){if(a.length===0)return{mode:"locked",options:[],...n?{invalidReason:"Model overrides are locked by runner"}:{}};if(a.includes("*"))return{mode:"combobox",options:Ir(e)};let l=[...new Set(a.map(d=>d.trim()).filter(Boolean))];return{mode:"select",options:l,...n&&!l.includes(n)?{invalidReason:`Model "${n}" is not allowed on ${bt(s)}`}:{}}}return!s&&i.length>0&&i.every(d=>Array.isArray(d.allowed_models)&&d.allowed_models.length===0)?{mode:"locked",options:[],...n?{invalidReason:"Model overrides are locked by runner"}:{}}:{mode:"combobox",options:Ir(e)}}function Io(r,i,e,t){let n=e?.trim(),s;if(r&&n){let a=qt(r,n);Array.isArray(a?.thinking_levels)&&(s=a.thinking_levels.filter(l=>Ht.includes(l)))}else if(n&&i.length>0){let l=i.map(d=>qt(d,n)).filter(d=>!!d).map(d=>d.thinking_levels).filter(d=>Array.isArray(d));if(l.length>0){let d=new Set;for(let p of l)for(let h of p)Ht.includes(h)&&d.add(h);s=Ht.filter(p=>d.has(p))}}if(s===void 0&&(n&&xo.has(n.toLowerCase())?s=[]:s=[...Ht]),s.length===0){let a=n?`${n} does not support thinking levels`:"Harness does not support thinking levels";return{supported:!1,levels:[],reason:a,...t?{invalidReason:a}:{}}}return t&&!s.includes(t)?{supported:!0,levels:s,invalidReason:`${n||"Harness"} does not support thinking "${t}"`}:{supported:!0,levels:s}}function So(r){let i=new Map;for(let e of r)for(let t of vt(e))i.has(t.name)||i.set(t.name,t);return[...i.values()]}function Sr(r){return r.map(i=>i?.trim()).filter(Boolean).join(" \xB7 ")}function le(r,i,e,t=Date.now()){let n=i.runnerId?.trim()||void 0,s=i.harness?.trim()||void 0,a=i.model?.trim()||void 0,l=i.thinking||void 0,d=!!(n||s||a||l),p=r?.requires,h=!!p?.invalid,u=p?.harness?.trim()||void 0,f=(p?.labels??[]).map(S=>S.trim()).filter(Boolean),m=!!(u&&s&&u!==s),x=s??u,k=e.map(S=>{let Q=S.status==="online",ge=vt(S),ke=Wt(S),gt=qt(S,ke)?.default_model?.trim()||void 0,Ye=S.default_thinking||void 0,Xe=h?{compatible:!1,reason:"invalid skill requires"}:m?{compatible:!1,reason:`requires ${u}`}:_o(S,x,f),We=Q&&Xe.compatible&&(!S.exclusive||Ni(p,S)),Lt=Q?void 0:$o(S,t);return{runnerId:S.runner_id,displayName:bt(S),runtime:S,online:Q,compatible:Xe.compatible,autoEligible:We,...Xe.reason?{incompatibleReason:Xe.reason}:{},...Lt?{offlineAge:Lt}:{},...ke?{defaultHarness:ke}:{},...gt?{defaultModel:gt}:{},...Ye?{defaultThinking:Ye}:{},availableHarnesses:ge}}),y=k.filter(S=>S.online),b=k.filter(S=>S.autoEligible),_=n?k.find(S=>S.runnerId===n):void 0,E,I=[],C=[];n?(E=_?.runtime,I=_&&_.online&&_.compatible?[_.runtime]:[],C=_?_.availableHarnesses:[]):(I=b.map(S=>S.runtime),I.length===1?(E=I[0],C=vt(E)):C=So(I.length>0?I:y.map(S=>S.runtime)));let A=E?Wt(E):I.length>0?(()=>{let S=new Set(I.map(Q=>Wt(Q)).filter(Boolean));return S.size===1?[...S][0]:void 0})():void 0,H=s??r?.harness?.trim()??u??A,D=E&&qt(E,H)?.default_model?.trim()||void 0,G=a??r?.model?.trim()??D,W=E?.default_thinking||void 0,X=Io(E,I,H,l),re=l??r?.thinking??(X.supported?W:void 0),se=Ro(E,I,H,a),be=n?Ue(n,_?.runtime.labels):void 0,J={eligibleRunners:I,...E?{resolvedRunner:E}:{},runners:k,harnessChoices:C,...H?{effectiveHarness:H}:{},...G?{effectiveModel:G}:{},...re?{effectiveThinking:re}:{},modelPolicy:se,thinkingPolicy:X,hasOverrides:d,...be?{pinnedRunnerLabel:be}:{}};if(h)return{...J,status:"invalid",tone:"error",ctaMode:"disabled",summary:"Skill requires is invalid",detail:"Fix this skill\u2019s `requires:` declaration before running it.",canStartRunner:!1};if(m)return{...J,status:"invalid",tone:"error",ctaMode:"disabled",summary:`Requires harness ${u}`,detail:`This skill requires harness "${u}" (conflicts with "${s}").`,canStartRunner:!1};if(_&&!_.compatible)return{...J,status:"invalid",tone:"error",ctaMode:"disabled",summary:`${_.displayName} incompatible (${_.incompatibleReason})`,detail:`${_.displayName} cannot run this skill: ${_.incompatibleReason}.`,canStartRunner:!1};if(se.invalidReason)return{...J,status:"invalid",tone:"error",ctaMode:"disabled",summary:se.invalidReason,detail:se.invalidReason,canStartRunner:!1};if(X.invalidReason)return{...J,status:"invalid",tone:"error",ctaMode:"disabled",summary:X.invalidReason,detail:X.invalidReason,canStartRunner:!1};if(n){if(!_||!_.online){let S=_?.displayName??n,Q=_?.offlineAge,ge=Q?` (${Q})`:"";return{...J,status:"pinned_offline",tone:"warn",ctaMode:"queue",summary:`${S} (offline)${Q?` \xB7 ${Q}`:""}`,detail:`${S} is offline${ge}. Switch to Auto or queue for when it returns.`,canStartRunner:y.length===0,pinnedMissingOrOffline:{runnerId:n,displayName:S,...Q?{offlineAge:Q}:{}}}}return{...J,status:"ready_pinned",tone:"ok",ctaMode:"run",summary:Sr([_.displayName,H,G,re]),canStartRunner:!1}}if(y.length===0)return{...J,status:"no_runner_online",tone:"offline",ctaMode:"queue",summary:"No runner online",detail:"Start the local runner to execute immediately, or queue for later.",canStartRunner:!0};if(b.length===1){let S=b[0],Q=Sr([H,G,re]);return{...J,status:"ready_auto_single",tone:"ok",ctaMode:"run",summary:Q?`Auto \u2192 ${S.displayName} \xB7 ${Q}`:`Auto \u2192 ${S.displayName}`,canStartRunner:!1}}if(b.length>1){let S=Sr([H,G??(H?"default":void 0),re]);return{...J,status:"ready_auto_multi",tone:"ok",ctaMode:"run",summary:S?`Auto (${b.length} eligible) \xB7 ${S}`:`Auto (${b.length} eligible)`,canStartRunner:!1}}let V=k.find(S=>!S.online&&S.compatible&&(!S.runtime.exclusive||Ni(p,S.runtime))),$=[...f.length?f:[],...x?[x]:[]],R=$.length?`Requires ${$.join(", ")}`:"",P=y.some(S=>S.compatible&&S.runtime.exclusive),O,Z;if(V&&R){let S=V.offlineAge?` (${V.offlineAge})`:"";O=`${R} \u2014 ${V.displayName} offline${S}`,Z=`${V.displayName} matches ${$.join(", ")} but is offline${S}.`}else R?(O=`${R} \u2014 no matching runner`,Z=`No online runner satisfies ${$.join(", ")}.`):P?(O="Exclusive runners only \u2014 pick a runner",Z="Online runners are in exclusive mode. Pin a runner explicitly or queue."):(O="No eligible runner online",Z="No online runner can currently claim this skill.");return{...J,status:"unroutable",tone:"warn",ctaMode:"queue",summary:O,detail:Z,canStartRunner:!1}}var To=["summary","message","text","body","description","title","reason"];function xt(r){return r.replace(/```[\s\S]*?```/g," ").replace(/^\s*---\s*[\s\S]*?\s*---\s*/," ").replace(/---\s*(?:title|name|id|skill|kind)\s*:[\s\S]*?---\s*/gi," ").replace(/\[\[[^\]|#]+::[^\]|#]+(?:#[^\]|]*)?\|([^\]]+)\]\]/g,"$1").replace(/\[\[[^\]|#]+::([^\]|#]+)(?:#[^\]|]*)?\]\]/g,(i,e)=>String(e).replace(/[_-]+/g," ").trim()).replace(/`([^`]*)`/g,"$1").replace(/^\s*#{1,6}\s+/gm,"").replace(/[*_~>|]+/g," ").replace(/\[([^\]]+)\]\([^)]*\)/g,"$1").replace(/\s+/g," ").trim()}function Cr(r){let i=(r.body??"").trim();if(!i)return"";if(r.mime==="application/json"||i.startsWith("{")||i.startsWith("["))try{let t=JSON.parse(i);if(t&&typeof t=="object"&&!Array.isArray(t)){let n=t,s=[];for(let a of To){let l=n[a];typeof l=="string"&&l.trim()&&s.push(l.trim())}return xt(s.join(" "))}return""}catch{}return xt(i)}function ji(r){let i=xt(r.title??""),e=Cr(r).slice(0,240).trim();return[i,e].filter(Boolean).join(" ").replace(/\s+/g," ").trim().slice(0,320).trim()}function st(r,i=280){let e=Cr(r);return e?e.length>i?`${e.slice(0,i-1).trimEnd()}\u2026`:e:""}function Mr(r){let i=[],e=new Set,t=/\[\[([^\]|#]+::[^\]|#]+)(?:#[^\]|]*)?(?:\|[^\]]*)?\]\]/g,n;for(;(n=t.exec(r))!==null;){let s=n[1].trim();!s||e.has(s)||(e.add(s),i.push(s))}return i}function Ui(r){if(r.source!=="ingest")return;let i=r.provenance;if(!i||typeof i!="object")return;let e=i.blob_id;if(typeof e!="string")return;let t=e.replace(/^sha256:/i,"").trim().toLowerCase();if(!/^[0-9a-f]{12,}$/.test(t))return;let n=(r.label_skill??"").trim()||"document";if(!n.startsWith("escurel:"))return`markdown/instances/${n}/doc-${t.slice(0,12)}.md`}function Wi(r){return typeof r!="string"?!1:r==="escurel"||r.startsWith("escurel:")||r.startsWith("escurel-")}function Ut(r){return r.replace(/\.md$/i,"").replace(/[_-]+/g," ").replace(/\s+/g," ").trim().replace(/\b\w/g,i=>i.toUpperCase())}function Eo(r){let i=r.frontmatter_excerpt;if(i&&typeof i=="object"){if(typeof i.title=="string"&&i.title.trim())return i.title.trim();if(typeof i.name=="string"&&i.name.trim())return i.name.trim()}return r.slug&&r.slug.trim()?Ut(r.slug):Ut(q(r.page_id)||je(r.page_id)||r.page_id)}var Co=new Set(["the","and","for","from","with","this","that","into","have","been","will","about","after","before","under","over","between","across","during","until","against","sent","draft","review","check","all","are","but","not","was","were","has","had","can","may","one","two","per","via","new","old","now","our","your","its","their","der","die","das","und","f\xFCr","mit","von","auf","aus","bei","nach","\xFCber","eine","einer","eines","einem","einen","dem","den","des","ist","sind","wurde","wird"]);function jt(r){let i=new Set;for(let e of r.toLowerCase().split(/[^a-z0-9äöüß]+/i))e.length<3||Co.has(e)||/^20\d{2}$/.test(e)||/^q[1-4]$/.test(e)||i.add(e);return i}function Mo(r,i,e){let t=r.frontmatter_excerpt??{},n=Array.isArray(t.tags)?t.tags.join(" "):typeof t.tags=="string"?t.tags:"",s=typeof t.summary=="string"?t.summary:"",a=typeof t.statement=="string"?t.statement:"",l=typeof t.id=="string"?t.id:"";return[i,r.slug??"",l,n,s,a,e].join(" ")}function qi(r,i){let e=0;for(let t of r)i.has(t)&&e++;return e}function Ki(r,i,e){let n=[],s=new Set;for(let b of e?.wikilinkPages??[])!b.pageId||Wi(b.skill)||s.has(b.pageId)||(s.add(b.pageId),n.push({pageId:b.pageId,title:b.title.trim()||Ut(q(b.pageId)),skill:b.skill,snippet:"",reason:"Referenced in event",confidence:"high",source:"wikilink",score:10}));let a=new Map;for(let b of i){if(!b.page_id||b.page_kind==="skill"||Wi(b.skill)||s.has(b.page_id))continue;let _=xt(b.snippet??""),E=a.get(b.page_id);if(!E)a.set(b.page_id,{hit:b,snippet:_});else{let I=b.score>E.hit.score?b:E.hit,C=b.score>E.hit.score?_||E.snippet:E.snippet||_;a.set(b.page_id,{hit:I,snippet:C})}}let l=[...a.values()].sort((b,_)=>_.hit.score-b.hit.score),d=e?.ingestDoc?.pageId,p=`${r.title??""} ${Cr(r)}`,h=jt(p),u=jt(r.title??""),f=[];for(let{hit:b,snippet:_}of l){let E=Eo(b),I=typeof b.similarity=="number"?b.similarity:void 0,C=!!(d&&b.page_id===d),A=jt(Mo(b,E,_)),H=jt(`${E} ${b.slug??""}`),D=qi(h,A),G=qi(u,H),W=I!==void 0&&I>=.45;if(!C&&!W&&D<2&&G<1)continue;let X=f.length===0&&n.length===0,re=I!==void 0&&I>=.55||D>=3||X&&(W||G>=1||D>=2);f.push({pageId:b.page_id,title:E,skill:b.skill,snippet:_,reason:C?"Uploaded document":X&&re?"Best match":"Semantic match",confidence:C?"medium":re?"high":"medium",source:C?"ingest_doc":"semantic",score:b.score})}let m=e?.ingestDoc,x=!!(m&&f.some(b=>b.pageId===m.pageId)),k=!!(m&&!s.has(m.pageId)&&!x),y=Math.max(0,4-n.length-(k?1:0));for(let b of f){if(n.length>=4)break;s.has(b.pageId)||n.filter(_=>_.source==="semantic").length>=y&&b.source==="semantic"||(s.add(b.pageId),n.push(b))}return m&&!s.has(m.pageId)&&n.length<4&&(s.add(m.pageId),n.push({pageId:m.pageId,title:m.title.trim()||Ut(q(m.pageId)),skill:m.skill||"document",snippet:"",reason:"Uploaded document",confidence:n.length===0?"medium":"low",source:"ingest_doc",score:.1})),n.slice(0,4)}function Kt(r){let i=r.provenance?.triage_for_event_id;return typeof i=="string"&&i.trim()?i.trim():void 0}function Po(r){let i=[],e=xt(r),t=e.length>240?`${e.slice(0,237).trimEnd()}\u2026`:e,n=/markdown\/instances\/[a-zA-Z0-9_-]+\/[a-zA-Z0-9._-]+\.md/g,s;for(;(s=n.exec(r))!==null;)i.push({pageId:s[0],rationale:t});for(let a of Mr(r))i.push({wikilink:a,rationale:t});return i}function Gi(r,i,e){let t={helperEventId:r,...e.runId?{runId:e.runId}:{},mode:e.mode,...e.harness?{harness:e.harness}:{},status:"queued",steps:[],suggestedCandidates:[]},n=i.filter(l=>l.root_event_id===r||e.runId&&l.run_id===e.runId).slice().sort((l,d)=>(l.at??"").localeCompare(d.at??"")),s=new Set,a=l=>{for(let d of Po(l)){let p=d.pageId??d.wikilink??"";!p||s.has(p)||(s.add(p),t.suggestedCandidates.push(d))}};for(let l of n){!t.runId&&l.run_id&&(t.runId=l.run_id);let d;if(l.body&&l.body.trim().startsWith("{"))try{let p=JSON.parse(l.body);p&&typeof p=="object"&&(d=p)}catch{}if(l.title==="run-started")t.status==="queued"&&(t.status="running");else if(l.title==="run-progress"){t.status==="queued"&&(t.status="running");let p=d?.plan;if(Array.isArray(p)){let h=[];for(let u of p){let f=typeof u=="string"?u.trim():u&&typeof u=="object"&&typeof u.step=="string"?u.step.trim():"";f&&(h.push(f),a(f))}h.length&&(t.steps=h)}}else if(l.title==="run-finished"){let p=typeof d?.status=="string"?d.status.trim().toLowerCase():"",h=["failed","dead_letter","cancelled","error"].includes(p),u=f=>{if(!Array.isArray(f)||t.steps.length>0)return;let m=[];for(let x of f){let k=typeof x=="string"?x.trim():x&&typeof x=="object"&&typeof x.step=="string"?x.step.trim():"";k&&(m.push(k),a(k))}m.length&&(t.steps=m)};if(h){t.status="failed";let f=typeof d?.error=="string"&&d.error.trim()?d.error.trim():typeof d?.summary=="string"&&d.summary.trim()?d.summary.trim():"",m=typeof d?.reason=="string"&&d.reason.trim()?d.reason.trim():"";t.summary=f||(m&&m!=="permanent"?m:"Harness run failed. Open run to inspect the transcript.")}else if(t.status="completed",d){u(d.plan);let f=typeof d.summary=="string"&&d.summary.trim()?d.summary.trim():typeof d.note=="string"&&d.note.trim()?d.note.trim():void 0;f&&(t.summary=f,a(f))}else l.body?.trim()&&(t.summary=l.body.trim(),a(t.summary))}else if(l.title==="run-failed"){t.status="failed";let p=typeof d?.error=="string"&&d.error.trim()?d.error.trim():typeof d?.summary=="string"&&d.summary.trim()?d.summary.trim():l.body?.trim()||"Harness run failed.";t.summary=p}}return t}function Qi(r,i){let e=i.skillId.trim();if(!e)throw new Error("A skill is required to ask a harness to triage this event.");let t=i.harness?.trim(),n=i.model?.trim(),s=i.thinking,a=i.runnerLabel?.trim(),l=i.runnerId?.trim(),d=a||(l?l.startsWith("runner:")?l:Ue(l):void 0),p={};t&&(p.harness=t),d&&(p.labels=[d]);let h=st(r,500),u=[`Triage unassigned inbox event \`${r.event_id}\`.`,r.title?`Title: ${r.title}`:"",`Original skill: ${r.label_skill||"unknown"}`,r.source?`Source: ${r.source}`:"",i.linkedDocPageId?`Linked uploaded document: \`${i.linkedDocPageId}\``:"",h?`Excerpt: ${h}`:"","","Search the knowledge base with `search` and `list_instances` to find the best matching target record.",i.mode==="plan"?"Report the top 1\u20133 candidate `markdown/instances/...md` page IDs and a one-line reason for each via `report_progress`. Do not modify or assign the event yet.":`Call \`assign_event\` with \`event_id: "${r.event_id}"\` and the best matching \`instance_page_id\` (or create a new record first if none exists).`].filter((f,m,x)=>f!==""||m>0&&x[m-1]!=="");return{label_skill:e,source:"workbench",mime:"text/plain",title:`Triage: ${r.title||r.event_id}`,body:u.join(`
`).trim(),provenance:{manual:{mode:i.mode,...t?{harness:t}:{},...n?{model:n}:{},...s?{thinking:s}:{}},...p.harness||p.labels?{requires:p}:{},triage_for_event_id:r.event_id}}}function Yi(r,i){let e=st(r,500);return[`Please triage unassigned Escurel inbox event \`${r.event_id}\`.`,r.title?`- Title: ${r.title}`:"",`- Skill: ${r.label_skill||"unknown"}`,r.source?`- Source: ${r.source}`:"",i?`- Uploaded document: \`${i}\``:"",e?`- Excerpt: ${e}`:"","","Use `search` (and `list_instances` if needed) to find the best matching record, confirm it briefly, and assign it with `assign_event` (`event_id`, `instance_page_id`). If no suitable record exists, suggest creating one first."].filter((n,s,a)=>n!==""||s>0&&a[s-1]!=="").join(`
`).trim()}function Ao(r){return r.toLowerCase().replace(/ä/g,"ae").replace(/ö/g,"oe").replace(/ü/g,"ue").replace(/ß/g,"ss").normalize("NFD").replace(/[\u0300-\u036f]/g,"").replace(/[^a-z0-9]+/g,"-").replace(/^-+|-+$/g,"").slice(0,64).replace(/-+$/g,"")||`record-${Date.now()}`}function Er(r){return/^[a-zA-Z0-9._-]+$/.test(r)?r:JSON.stringify(r)}function Xi(r,i){let e=i.title.trim()||i.event.title?.trim()||"Untitled record",t=Ao(e),n=`markdown/instances/${r.id}/${t}.md`,s=new Set(r.required_frontmatter??[]),a=new Map((r.fields??[]).map(m=>[m.name,m])),l=i.fieldValues??{},d=["---","kind: instance",`id: ${Er(t)}`,`skill: ${Er(r.id)}`],p=new Set(["kind","id","skill"]),h=(m,x)=>{p.has(m)||!x.trim()||(p.add(m),d.push(`${m}: ${Er(x.trim())}`))};s.has("name")||!s.has("title")&&a.has("name")&&!a.has("title")?h("name",l.name||e):h("title",l.title||e);for(let m of s){if(p.has(m))continue;let x=a.get(m),k=l[m]?.trim();if(k)h(m,k);else if(m==="at"||x?.kind==="date"||x?.kind==="datetime"){let y=(i.event.at??"").trim(),b=x?.kind==="date"?y?y.slice(0,10):new Date().toISOString().slice(0,10):y||new Date().toISOString();h(m,b)}else x?.kind==="enum"&&x.values&&x.values.length>0?h(m,x.values[0]):x?.kind==="bool"?h(m,"false"):(x?.kind==="int"||x?.kind==="float")&&h(m,"0")}for(let[m,x]of Object.entries(l))!p.has(m)&&x.trim()&&h(m,x);d.push("---");let u=["",`# ${e}`,""],f=(i.summary??"").trim()||st(i.event,500);if(f&&u.push(f,""),i.linkedDocPageId){let m=q(i.linkedDocPageId),x=i.linkedDocPageId.split("/")[2]||"document";m&&u.push(`Source document: [[${x}::${m}]]`,"")}return u.push(`Created from inbox event \`${i.event.event_id}\`.`,""),{pageId:n,content:d.join(`
`)+u.join(`
`)}}var Ji=Object.freeze({"--vscode-font-family":'"Lato", "Roboto", system-ui, sans-serif',"--vscode-font-size":"13px","--vscode-editor-font-family":"ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace","--vscode-editor-background":"#FFFFFF","--vscode-sideBar-background":"#F8FAFC","--vscode-editorWidget-background":"#F8FAFC","--vscode-menu-background":"#FFFFFF","--vscode-menu-foreground":"#0F172A","--vscode-menu-border":"#E2E8F0","--vscode-menu-selectionBackground":"#F1F5F9","--vscode-menu-selectionForeground":"#0F172A","--vscode-foreground":"#0F172A","--vscode-descriptionForeground":"#475569","--vscode-widget-border":"#E2E8F0","--vscode-panel-border":"#E2E8F0","--vscode-focusBorder":"#0B5D56","--vscode-button-background":"#0B5D56","--vscode-button-foreground":"#FFFFFF","--vscode-button-hoverBackground":"#094A44","--vscode-button-secondaryBackground":"#F8FAFC","--vscode-button-secondaryForeground":"#0F172A","--vscode-button-secondaryHoverBackground":"#E2E8F0","--vscode-badge-background":"#F1F5F9","--vscode-badge-foreground":"#0F172A","--vscode-input-background":"#FFFFFF","--vscode-input-foreground":"#0F172A","--vscode-input-border":"#CBD5E1","--vscode-list-hoverBackground":"#F1F5F9","--vscode-editor-inactiveSelectionBackground":"#E2E8F0","--vscode-textLink-foreground":"#0B4F4A","--vscode-textLink-activeForeground":"#093E3A","--vscode-textBlockQuote-background":"#F8FAFC","--vscode-textCodeBlock-background":"#F8FAFC","--vscode-charts-purple":"#6D28D9","--vscode-charts-blue":"#0B4F4A","--vscode-charts-orange":"#B45309","--vscode-charts-green":"#047857","--vscode-errorForeground":"#B91C1C","--vscode-editorWarning-foreground":"#92400E","--vscode-editorInfo-foreground":"#0B4F4A","--vscode-widget-shadow":"rgba(15, 23, 42, 0.08)","--escurel-danger-solid-bg":"#B91C1C","--escurel-danger-solid-fg":"#FFFFFF"}),Zi=Object.freeze({"--vscode-editor-background":"#0F172A","--vscode-sideBar-background":"#0B1220","--vscode-editorWidget-background":"#162033","--vscode-menu-background":"#162033","--vscode-menu-foreground":"#E2E8F0","--vscode-menu-border":"#293548","--vscode-menu-selectionBackground":"#1E293B","--vscode-menu-selectionForeground":"#F8FAFC","--vscode-foreground":"#E2E8F0","--vscode-descriptionForeground":"#94A3B8","--vscode-widget-border":"#293548","--vscode-panel-border":"#293548","--vscode-focusBorder":"#2DD4BF","--vscode-button-background":"#2DD4BF","--vscode-button-foreground":"#042F2E","--vscode-button-hoverBackground":"#14B8A6","--vscode-button-secondaryBackground":"#1E293B","--vscode-button-secondaryForeground":"#E2E8F0","--vscode-button-secondaryHoverBackground":"#293548","--vscode-badge-background":"#1E293B","--vscode-badge-foreground":"#E2E8F0","--vscode-input-background":"#0B1220","--vscode-input-foreground":"#E2E8F0","--vscode-input-border":"#334155","--vscode-list-hoverBackground":"#1E293B","--vscode-editor-inactiveSelectionBackground":"#293548","--vscode-textLink-foreground":"#5EEAD4","--vscode-textLink-activeForeground":"#99F6E4","--vscode-textBlockQuote-background":"#162033","--vscode-textCodeBlock-background":"#162033","--vscode-charts-purple":"#A78BFA","--vscode-charts-blue":"#5EEAD4","--vscode-charts-orange":"#FBBF24","--vscode-charts-green":"#34D399","--vscode-errorForeground":"#F87171","--vscode-editorWarning-foreground":"#FBBF24","--vscode-editorInfo-foreground":"#5EEAD4","--vscode-widget-shadow":"rgba(2, 6, 23, 0.45)","--escurel-danger-solid-bg":"#DC2626","--escurel-danger-solid-fg":"#FFFFFF"});function Gt(r){return Object.entries(r).map(([i,e])=>`  ${i}: ${e};`).join(`
`)}var Pd=`:root {
  color-scheme: light;
${Gt(Ji)}
}

@media (prefers-color-scheme: dark) {
  :root:not([data-theme="light"]) {
    color-scheme: dark;
${Gt(Zi).split(`
`).map(r=>`  ${r}`).join(`
`)}
  }
}

:root[data-theme="light"],
[data-theme="light"] {
  color-scheme: light;
${Gt(Ji)}
}

:root[data-theme="dark"],
[data-theme="dark"] {
  color-scheme: dark;
${Gt(Zi)}
}`;var Ke=class extends Error{constructor(i,e,t){super(i),this.name="EscurelRpcError",this.code=e,this.status=t}};function en(r){return r!==null&&typeof r=="object"?r:void 0}function Qt(r,i="The request failed."){if(r instanceof Ke)return r;if(typeof r=="string")return new Ke(r||i);let e=en(r),t=[en(e?.data)?.code,e?.code].find(a=>typeof a=="string"&&a!==""),n=typeof e?.status=="number"?e.status:void 0,s=typeof e?.message=="string"&&e.message?e.message:i;return new Ke(s,t,n)}function oe(r){return r instanceof Error?r.message:String(r)}function Do(r){if(!(r.label_skill!=="escurel:run-control-result"||!r.body))try{let i=JSON.parse(r.body);if(!i||typeof i!="object")return;let e=i;if(typeof e.action!="string"||typeof e.outcome!="string")return;let t=r.provenance?.control;return{action:e.action,outcome:e.outcome,runId:typeof e.run_id=="string"?e.run_id:null,detail:typeof e.detail=="string"?e.detail:null,newRunId:typeof e.new_run_id=="string"?e.new_run_id:void 0,requestEventId:typeof t?.request_event_id=="string"?t.request_event_id:void 0}}catch{return}}function yt(r){switch(r.outcome){case"cancelled":return"Run cancelled.";case"injected":return"Message sent. The agent reads it as its next turn.";case"unsupported":return`This agent${r.detail?` (${r.detail})`:""} cannot take a message while it runs.`;case"not_live":return`That run is not running any more${r.detail?` (${r.detail})`:""}.`;case"requeued":{let i=r.action==="retry"?"Retried":"Requeued";return r.newRunId?`${i}; a new run has started.`:`${i}.`}case"paused":return"Agents paused.";case"resumed":return"Agents resumed.";case"refused":return r.detail?`The runner refused: ${r.detail}.`:"The runner refused that request.";default:return r.outcome}}function Lo(r,i){for(let e of r){let t=Do(e);if(t?.action===i.action&&t.requestEventId===i.eventId&&(!i.runId||t.runId===i.runId))return t}}async function tn(r,i,e=5){let t;for(let n=0;n<e;n+=1){let{events:s,next_cursor:a,has_more:l}=await r(t),d=Lo(s,i);if(d)return d;if(!l||!a)return;t=a}}async function rn(r){let i=r.now()+r.timeoutMs,e=!1;for(;!r.cancelled()&&r.now()<i;){try{let t=await r.find();if(e=!1,t!==void 0)return{kind:"result",result:t}}catch{e=!0}if(r.cancelled())break;await r.sleep(r.intervalMs)}return r.cancelled()?{kind:"cancelled"}:{kind:"timeout",lookupFailed:e}}var Pr=8192;function Fo(r,i){let e=(i??"").trim().toLowerCase(),t=r?.harnesses?.find(n=>n.name.trim().toLowerCase()===e);return typeof t?.supports_inject=="boolean"?t.supports_inject:void 0}function nn(r){if(r.status!=="running")return;let i=r.harness?.trim();if(!i)return{available:!1,reason:"This run does not say which agent runs it, so it cannot be steered from here."};switch(Fo(r.heldBy,i)){case!0:return{available:!0};case!1:return{available:!1,reason:`The ${i} agent cannot take a message while it runs.`};case void 0:return{available:!0,hint:`Whether the ${i} agent can take a message is not known here; the runner says if it cannot.`}}}function kt(r){if(!r.trim())return"Write a message first.";if(new TextEncoder().encode(r).length>Pr)return"The message is too long: at most 8 KiB."}function sn(r){switch(r.kind){case"refused":return{sent:!1,message:r.message};case"result":return{sent:r.result.outcome==="injected",message:yt(r.result)};case"timeout":return{sent:!0,message:r.lookupFailed?"Sent, but the answer could not be read. The run shows the message if it arrived.":"Sent. The runner has not answered yet; the run shows the message when it arrives."};case"cancelled":return{sent:!1,message:"Not sent."}}}var Bo="escurel:run-control",zo="escurel:run-control-result";function ot(r){let i=r.filter(s=>s.status==="online"),e=new Map,t=0,n=0;for(let s of i){t+=s.live_runs??0,n+=s.max_concurrent??0;for(let a of s.harnesses??[]){if(a.available===!1)continue;let l=a.name.trim().toLowerCase();if(!l)continue;let d=e.get(l);d?d.supports_inject!==!0&&a.supports_inject===!0&&e.set(l,a):e.set(l,a)}}return{onlineCount:i.length,onlineRunners:i,harnesses:[...e.values()],liveRuns:t,maxConcurrent:n}}function at(r){let i=r.skill.trim();if(!i)throw new Error("A skill name is required to trigger a run.");let e=r.pageId?.trim(),t=r.harness?.trim(),n=r.model?.trim(),s=r.thinking,a=r.runnerLabel?.trim(),l=r.runnerId?.trim(),d=a||(l?l.startsWith("runner:")?l:Ue(l):void 0),p=r.title?.trim()||(e?q(e):"Started from the workbench"),h=r.body?.trim()||"Started from the workbench.",u={mode:r.mode,...t?{harness:t}:{},...n?{model:n}:{},...s?{thinking:s}:{}},f={};t&&(f.harness=t),d&&(f.labels=[d]);let m={manual:u,...f.harness||f.labels?{requires:f}:{},...r.extraProvenance??{}},x=r.eventId?.trim();return{...x?{event_id:x}:{},label_skill:i,...e?{instance_page_id:e}:{},source:"workbench",mime:"text/plain",title:p,body:h,provenance:m}}function on(r){let i=r.skill.trim(),e=r.planRunId.trim();if(!i)throw new Error("A skill name is required to approve a plan.");if(!e)throw new Error("Approving a plan needs the plan run id.");let t=r.pageId?.trim(),n=r.harness?.trim(),s=r.model?.trim(),a=r.thinking,l=r.runnerLabel?.trim(),d=r.runnerId?.trim(),p=l||(d?d.startsWith("runner:")?d:Ue(d):void 0),h=[];p&&h.push(p);for(let k of r.requiresLabels??[]){let y=k.trim();y&&!h.includes(y)&&h.push(y)}let u=r.requiresHarness?.trim()||(h.length>0&&n?n:void 0),f={};u&&(f.harness=u),h.length>0&&(f.labels=h);let m=r.title?.trim()||(t?q(t):"Started from the workbench"),x=r.body?.trim()||"Started from the workbench.";return{label_skill:i,...t?{instance_page_id:t}:{},source:"workbench",mime:"text/plain",title:m,body:x,provenance:{manual:{mode:"run",...n?{harness:n}:{},...s?{model:s}:{},...a?{thinking:a}:{},approved_plan_run_id:e},...f.harness||f.labels?{requires:f}:{}}}}function Oo(r){let i={action:r.action};if(r.action==="cancel"||r.action==="retry"||r.action==="inject"){let t=r.runId.trim();if(!t)throw new Error(`${r.action} needs the run (a run id)`);i.run_id=t}if(r.action==="inject"){let t=kt(r.text);if(t)throw new Error(`inject needs a message: ${t}`);i.text=r.text}else if(r.action==="requeue"){let t=r.eventId.trim();if(!t)throw new Error("requeue needs the dead-lettered event (an event id)");i.event_id=t}let e=r.reason?.trim();return e&&(i.reason=e),{label_skill:Bo,kind:"system",source:"workbench",mime:"application/json",body:JSON.stringify(i)}}async function Yt(r,i,e={}){if(!r.captureEvent||!r.listEvents)return{kind:"refused",message:"Run controls are not exposed by this transport."};let t;try{t=(await r.captureEvent(Oo(i))).event_id}catch(s){return{kind:"refused",message:s instanceof Error?s.message:String(s)}}let n="runId"in i?i.runId:void 0;return rn({find:()=>tn(s=>r.listEvents({label_skill:zo,newest_first:!0,include_system:!0,limit:50,...s?{cursor:s}:{}}),{eventId:t,action:i.action,...n?{runId:n}:{}}),now:e.now??Date.now,sleep:e.sleep??(s=>new Promise(a=>setTimeout(a,s))),timeoutMs:e.timeoutMs??3e4,intervalMs:e.intervalMs??500,cancelled:e.cancelled??(()=>!1)})}var an="escurel-agent";function ln(r,i){if(typeof i=="boolean"){i&&(r.render_viz=!0);return}i&&(i.renderViz&&(r.render_viz=!0),(i.vizTheme==="light"||i.vizTheme==="dark")&&(r.viz_theme=i.vizTheme),typeof i.vizWidth=="number"&&Number.isFinite(i.vizWidth)&&(r.viz_width=Math.max(240,Math.min(1600,Math.round(i.vizWidth)))))}function Ar(r,i){let e=new Set(i),t=r.is_admin===!0||r.role==="admin",n=s=>e.has(s);return{isAdmin:t,subject:r.subject,...typeof r.tenant=="string"?{tenant:r.tenant}:{},...typeof r.workspace=="string"?{workspace:r.workspace}:{},...typeof r.service=="string"?{service:r.service}:{},availableTools:[...e].sort((s,a)=>s.localeCompare(a)),hasRuns:n("list_events")||n("list_lineage")||n("get_run_tool_calls"),hasChat:n("list_messages")&&n("append_message"),hasAgents:n("list_instances")&&(n("usage_report")||n("list_runtimes")||n("list_events")),hasRuntimes:n("list_runtimes"),hasBackends:t&&(n("list_credentials")||n("list_endpoints")||n("validate_bindings")||n("list_packs")),hasWebhooks:t&&n("admin_webhook_deliveries"),hasInbox:n("list_inbox"),hasCaptureEvent:n("capture_event"),hasAssignEvent:n("assign_event"),hasDismissEvent:n("dismiss_event"),hasRunControl:n("capture_event")&&n("list_events")}}function Dr(r){return Array.isArray(r)?r.flatMap(i=>typeof i=="string"?[{name:i}]:i&&typeof i=="object"&&typeof i.name=="string"?[i]:[]):r&&typeof r=="object"&&Array.isArray(r.tools)?Dr(r.tools):[]}function Lr(r){if(r&&typeof r=="object"){let i=r;if(i.isError){let t=(Array.isArray(i.content)?i.content:[]).find(s=>typeof s=="object"&&s!==null&&"text"in s&&typeof s.text=="string"),n=i.structuredContent;throw Qt({message:t?.text,code:n?.code},"MCP tool call failed")}if("structuredContent"in i&&i.structuredContent!==void 0)return i.structuredContent;if(Array.isArray(i.content)){let e=i.content.find(t=>typeof t=="object"&&t!==null&&"text"in t&&typeof t.text=="string");if(e)try{return JSON.parse(e.text)}catch{return e.text}}}return r}function dn(r,i){let e={q:r};return i&&(i.k!==void 0&&(e.k=i.k),i.granularity!==void 0&&(e.granularity=i.granularity),i.page_kind!==void 0&&(e.page_kind=i.page_kind),i.skill!==void 0&&i.skill!==""&&(e.skill=i.skill),i.filter!==void 0&&(e.filter=i.filter)),e}function cn(r,i,e){let t={skill_id:r};if(i&&(t.cursor=i),e){let n=Object.entries(e);n[0]&&(t.frontmatter_key=n[0][0],t.frontmatter_value=n[0][1])}return t}function un(r="both"){return r==="inbound"||r==="in"?"in":r==="outbound"||r==="out"?"out":"both"}function pn(r,i){if(i&&typeof i=="object"){let e=i;if(Array.isArray(e.edges)){let s=[],a=[];for(let l of e.edges){if(!l||typeof l!="object")continue;let d=typeof l.src_page=="string"?l.src_page:void 0,p=typeof l.dst_page=="string"?l.dst_page:void 0,h=typeof l.link_skill=="string"?l.link_skill:void 0;p===r&&d&&d!==r?s.push({page_id:d,skill:h,direction:"inbound",link_type:"wikilink"}):d===r&&p?a.push({page_id:p,skill:h,direction:"outbound",link_type:"wikilink"}):d&&d!==r?s.push({page_id:d,skill:h,direction:"inbound",link_type:"wikilink"}):p&&p!==r&&a.push({page_id:p,skill:h,direction:"outbound",link_type:"wikilink"})}return{page_id:r,inbound:s,outbound:a}}let t=Array.isArray(e.inbound)?e.inbound:Array.isArray(e.backlinks)?e.backlinks:[],n=Array.isArray(e.outbound)?e.outbound:Array.isArray(e.links)?e.links:[];return{page_id:typeof e.page_id=="string"?e.page_id:r,inbound:t,outbound:n}}return{page_id:r,inbound:[],outbound:[]}}async function hn(r){if(r.getCapabilities)return r.getCapabilities();let[i,e]=await Promise.all([r.whoami().catch(()=>({subject:"local",is_admin:!1})),r.listTools().catch(()=>[])]);return Ar(i,e)}function No(){let i=globalThis.__TAURI__?.core?.invoke;if(!i)throw new Error("window.__TAURI__.core.invoke is not available");return i}var Vo=new Set(["list_skills","list_drafts","list_runtimes","list_instances","list_inbox"]),Ho={list_skills:3e4,list_drafts:15e3,list_inbox:15e3,list_runtimes:15e3,list_instances:1e4},Wo={update_page:["list_instances","list_skills","list_drafts"],delete_page:["list_instances","list_skills"],promote_draft:["list_drafts","list_inbox","list_instances","list_skills"],discard_draft:["list_drafts","list_inbox"],capture_event:["list_inbox"],assign_event:["list_inbox","list_instances"],dismiss_event:["list_inbox"]},fe=new Map,wt=new Map,lt=new Map,Fr=0,Br=0;function zr(r){return r===null||typeof r!="object"?JSON.stringify(r):Array.isArray(r)?`[${r.map(zr).join(",")}]`:`{${Object.entries(r).filter(([,e])=>e!==void 0).sort(([e],[t])=>e<t?-1:e>t?1:0).map(([e,t])=>`${JSON.stringify(e)}:${zr(t)}`).join(",")}}`}function Or(r,i){Fr+=1;let e=i&&i.length>0?new Set(i):null;if(!r&&!e)lt.clear();else for(let[t,n]of lt.entries())r&&!t.startsWith(r)||e&&!e.has(n.toolName)||lt.delete(t);for(let[t,n]of fe.entries())n.toolName!==""&&(r&&!t.startsWith(r)||e&&!e.has(n.toolName)||fe.delete(t))}function qo(r){if(Br+=1,Or(r),!r){wt.clear();for(let[i,e]of fe.entries())e.toolName===""&&fe.delete(i);return}for(let i of wt.keys())i.startsWith(r)&&wt.delete(i);for(let[i,e]of fe.entries())e.toolName===""&&i.startsWith(r)&&fe.delete(i)}var Ce=class{constructor(i){this.warmInFlight=null;this.workspace=i.workspace,this.targetId=i.targetId,this.onOfflineStale=i.onOfflineStale,this.invoke=i.invoke??No()}scopePrefix(){return`${this.targetId??""}|${this.workspace}|`}cacheKey(i,e,t){return`${this.scopePrefix()}${i}|${e}|${zr(t)}`}async rpc(i){try{return await this.invoke("mcp_call_cmd",i)}catch(e){throw Qt(e,"The Escurel daemon did not answer.")}}async callTool(i,e={}){if(!Vo.has(i)){let h=await this.rpc({workspace:this.workspace,method:"tools/call",params:{name:i,arguments:e}}),u=Lr(h),f=Wo[i];return f&&Or(this.scopePrefix(),f),u}let n=this.cacheKey("tools/call",i,e),s=lt.get(n);if(s){if(s.expiresAt>Date.now())return s.value;lt.delete(n)}let a=fe.get(n);if(a)return await a.promise;let l=Fr,d=Ho[i]??0,p=this.rpc({workspace:this.workspace,method:"tools/call",params:{name:i,arguments:e}}).then(h=>{let u=Lr(h);return d>0&&Fr===l&&lt.set(n,{toolName:i,value:u,expiresAt:Date.now()+d}),u}).finally(()=>{fe.get(n)?.promise===p&&fe.delete(n)});return fe.set(n,{toolName:i,promise:p}),await p}whoami(){return this.callTool("whoami")}async listTools(){return(await this.listToolDescriptors()).map(i=>i.name)}async listToolDescriptors(){let i=this.cacheKey("tools/list","",{}),e=wt.get(i);if(e)return[...e];let t=fe.get(i);if(t)return[...await t.promise];let n=Br,s=this.rpc({workspace:this.workspace,method:"tools/list",params:{}}).then(a=>{let l=Dr(a);return l.length>0&&Br===n&&wt.set(i,l),l}).finally(()=>{fe.get(i)?.promise===s&&fe.delete(i)});return fe.set(i,{toolName:"",promise:s}),[...await s]}async getCapabilities(){let[i,e]=await Promise.all([this.whoami().catch(()=>({subject:"local",is_admin:!1})),this.listTools().catch(()=>[])]);return Ar(i,e)}async listSkills(){let i=await this.callTool("list_skills");return[...Array.isArray(i)?i:i?.skills??[]]}listInstances(i,e,t){return this.callTool("list_instances",cn(i,e,t))}expand(i,e,t,n){let s={page_id:i};return e!==void 0&&(s.full=e),t!==void 0&&(s.raw=t),ln(s,n),this.callTool("expand",s)}search(i,e){return this.callTool("search",dn(i,e))}resolve(i){return this.callTool("resolve",{wikilink:i})}async neighbours(i,e="both"){let t=await this.callTool("neighbours",{page_id:i,direction:un(e)});return pn(i,t)}updatePage(i,e,t,n){return this.callTool("update_page",{page_id:i,content:e,base_sha256:t})}deletePage(i){return this.callTool("delete_page",{page_id:i})}async listDrafts(){let i=await this.callTool("list_drafts");return[...Array.isArray(i)?i:i?.drafts??[]]}async getDraft(i){let e=await this.callTool("get_draft",{draft_id:i});return"draft"in e?e.draft:e}diffDraft(i){return this.callTool("diff_draft",{draft_id:i})}promoteDraft(i,e){return this.callTool("promote_draft",{draft_id:i,...e?.content?{content:e.content}:{}})}discardDraft(i){return this.callTool("discard_draft",{draft_id:i})}async listAgents(){return(await this.callTool("list_instances",{skill_id:an,limit:100}))?.instances??[]}usageReport(i){return this.callTool("usage_report",{...i})}listRuntimes(){return this.callTool("list_runtimes",{})}listEvents(i){return this.callTool("list_events",{...i})}warmOfflineCache(){if(this.warmInFlight)return this.warmInFlight;let i=(async()=>{for(let e=0;e<5;e+=1){let t=await this.invoke("sync_delta_cached_cmd",{targetId:this.targetId,workspace:this.workspace,sinceCursor:null,limit:200});if(!t?.has_more||t?.offline_stale)break}})().catch(()=>{}).finally(()=>{this.warmInFlight=null});return this.warmInFlight=i,i}async listInbox(i={}){if(this.targetId&&this.targetId!=="local")try{let e=await this.callTool("list_inbox",{...i});return this.onOfflineStale?.(!1),i.cursor||this.warmOfflineCache(),e}catch(e){let t=e?.status,n=e?.code,s=e instanceof Error?e.message:String(e??""),l=!(n==="refresh_transport")&&(t===401||t===403||n==="tenant_suspended"||n==="auth_rejected"||/\b(401|403|unauthorized|forbidden|revoked|tenant_suspended)\b/i.test(s));if(i.cursor||l)throw e;try{let d=await this.invoke("sync_delta_cached_cmd",{targetId:this.targetId,workspace:this.workspace,sinceCursor:null,limit:200});if(d?.offline_stale){this.onOfflineStale?.(!0,d.cached_at_ms);let p=Array.isArray(d.events)?[...d.events]:[];return i.source&&(p=p.filter(h=>h.source===i.source)),i.label_skill&&(p=p.filter(h=>h.label_skill===i.label_skill)),i.oldest_first||p.reverse(),typeof i.limit=="number"&&i.limit>0&&(p=p.slice(0,i.limit)),{events:p,next_cursor:d.next_cursor,has_more:!1}}if(d?.cursor_expired)throw e}catch{}throw e}return this.onOfflineStale?.(!1),this.callTool("list_inbox",{...i})}captureEvent(i){return this.callTool("capture_event",{...i})}assignEvent(i,e){return this.callTool("assign_event",{event_id:i,instance_page_id:e})}dismissEvent(i){return this.callTool("dismiss_event",{event_id:i})}sendRunControl(i,e){return Yt(this,i,e)}listLineage(i){return this.callTool("list_lineage",{...i})}getRunToolCalls(i){return this.callTool("get_run_tool_calls",{...i})}async fetchRunTranscript(i){let e=await this.callTool("fetch_blob",{run_id:i});return e&&typeof e=="object"&&"blob"in e?e:{blob:null}}listMessages(i){return this.callTool("list_messages",{...i})}appendMessage(i){return this.callTool("append_message",{...i})}listCredentials(){return this.callTool("list_credentials",{})}listEndpoints(){return this.callTool("list_endpoints",{})}validateEndpoints(){return this.callTool("validate_endpoints",{})}validateBindings(){return this.callTool("validate_bindings",{})}queryInstance(i){return this.callTool("query_instance",{...i})}listPacks(){return this.callTool("list_packs",{})}listWebhookDeliveries(i){return this.callTool("admin_webhook_deliveries",i!==void 0?{limit:i}:{})}};function Xt(r){let i=[];for(let e of r??[])e.kind!=="event"||!e.event||!e.label.trim()||i.push({skill:M(e.event,100),label:M(e.label,80)});return i}var gn=200,jo=40,Nr=500,Uo=100,Ko=50,Go=4e3;function Jt(r){return r==null?"":typeof r=="string"?M(r,Nr):typeof r=="number"||typeof r=="boolean"?String(r):M(JSON.stringify(r)??"",Nr)}var $t=r=>r&&typeof r=="object"&&!Array.isArray(r)?r:void 0;function Qo(r){let i=$t(r);return i?{code:typeof i.code=="string"?i.code:"source_unavailable",message:typeof i.message=="string"?M(i.message,Nr):Jt(r)}:{code:"source_unavailable",message:Jt(r)}}function fn(...r){for(let i of r)if(typeof i=="string"){let e=i.trim();if(e!=="")return e}}function mn(r,i){if(i==="document"){let s=r.blocks??[],a=s.slice(0,Ko).map(m=>({anchor:M(String(m.anchor),80),text:he(String(m.content),Go)})),l=typeof r.chunks_total=="number"?r.chunks_total:s.length,d=$t(r.frontmatter)??{},p=fn(d.content_type,d.mime,d.mime_type),h=fn(d.title,d.filename,d.original_filename,r.page?.page_id),u=p?M(p,200):void 0,f=h?M(h,300):void 0;return{kind:"document",readOnly:!0,chunks:a,total:l,truncated:r.chunks_truncated===!0||l>a.length,...u?{contentType:u}:{},...f?{title:f}:{}}}let e=$t(r.backend_projection);if(!e)return;let t=typeof e.view=="string"?e.view:typeof e.source=="string"?e.source:"";if(e.issue!==void 0)return{kind:"issue",readOnly:!0,source:t,...Qo(e.issue)};if(Array.isArray(e.rows)){let s=e.rows.length>gn,a=e.rows.slice(0,gn).map(d=>$t(d)??{}),l=[];for(let d of a)for(let p of Object.keys(d))l.length<jo&&!l.includes(p)&&l.push(p);return{kind:"rows",readOnly:!0,source:t,columns:l.map(d=>M(d,80)),rows:a.map(d=>l.map(p=>Jt(d[p]))),truncated:e.truncated===!0||s}}let n=$t(e.fields);if(n)return{kind:"fields",readOnly:!0,source:t,fields:Object.entries(n).slice(0,Uo).map(([s,a])=>({name:M(s,80),value:Jt(a)}))}}function Zt(r){switch(r){case"markdown":return"Pages in this knowledge base";case"sql_view":return"SQL table";case"openapi":return"REST API";case"mcp":return"MCP tool";case"document":return"Uploaded documents";default:return r}}function vn(r){let i=/^P(?:(\d+)Y)?(?:(\d+)M)?(?:(\d+)W)?(?:(\d+)D)?(?:T(?:(\d+)H)?(?:(\d+)M)?)?$/.exec(r.trim());if(!i||r.trim()==="P"||r.trim().endsWith("T"))return;let t=["year","month","week","day","hour","minute"].map((n,s)=>{let a=Number(i[s+1]??0);return a>0?`${a} ${n}${a===1?"":"s"}`:""}).filter(Boolean);return t.length?t.join(" "):void 0}var er=864e5;function Yo(r){let i=/^P(?:(\d+)Y)?(?:(\d+)M)?(?:(\d+)W)?(?:(\d+)D)?(?:T(?:(\d+)H)?(?:(\d+)M)?(?:(\d+)S)?)?$/.exec(r.trim());if(!i||r.trim()==="P"||r.trim().endsWith("T"))return;let e=t=>Number(i[t]??0);return e(1)*365*er+e(2)*30*er+e(3)*7*er+e(4)*er+e(5)*36e5+e(6)*6e4+e(7)*1e3}var xn=/^\d{4}-\d{2}-\d{2}$/,bn=r=>{if(!r)return;let i=Date.parse(xn.test(r.trim())?`${r.trim()}T00:00:00Z`:r);return Number.isNaN(i)?void 0:i};function tr(r,i){let e=[],t=h=>typeof h=="string"?M(h,80):"",n=t(r.verified),s=t(r.generated),a=t(r.status),l=t(r.stale_after),d=!1;if(l){let h=Yo(l),u=bn(n);if(h!==void 0&&u!==void 0)d=u+h<i;else if(h===void 0){let f=bn(l);f!==void 0&&(d=f<i)}}d&&e.push("stale"),n&&e.push(`verified ${n}`),s&&e.push(xn.test(s)?`generated ${s}`:`generated by ${s}`),a&&e.push(`status ${a}`),l&&e.push(`stale after ${vn(l)??l}`);let p=Array.isArray(r.sources)?r.sources.length:0;return p&&e.push(`${p} ${p===1?"source":"sources"}`),{facts:e,stale:d}}var rr=r=>typeof r=="object"&&r!==null&&!Array.isArray(r);function yn(r){if(!rr(r)||r.instances!=="rows")return;let i=rr(r.linked)?r.linked:{},e=rr(r.issue)?r.issue:typeof r.issue=="string"?{code:"source_unavailable",message:r.issue}:void 0,t={sourceFields:rr(r.source)?Object.keys(r.source):[],linked:{enabled:i.enabled===!0,exists:i.exists===!0,orphan:i.orphan===!0}};return typeof r.fetched_at=="string"&&(t.fetchedAt=r.fetched_at),r.trust==="external"&&(t.external=r.kind==="mcp"?"MCP":"REST"),(r.trust==="external"||r.writable_via==="write_back")&&(typeof r.etag=="string"&&(t.etag=r.etag),Array.isArray(r.writable_columns)&&(t.writableColumns=r.writable_columns.filter(n=>typeof n=="string"))),e&&typeof e.code=="string"&&typeof e.message=="string"&&(t.issue={code:e.code,message:e.message}),t}function ir(r,i){if(!r)return!1;if(r.sourceFields.includes(i.name))return!0;let e=r.issue?.code==="source_unavailable"&&r.sourceFields.length===0,t=i.value===void 0||i.value===null||i.display==="";return e&&t}var Xo=new Set(["kind","type","skill","id","backend_ref"]),Jo=["title","name","subject","label"];function _t(r){let i=r.replace(/[-_]+/g," ").trim();return i.charAt(0).toUpperCase()+i.slice(1)}function Vr(r,i,e=Date.now()){let t=r.frontmatter??{},n=tr(i,e),s=r.page?.slug??r.page?.page_id.split("/").pop()?.replace(/\.md$/,"")??"",a=Jo.map(m=>t[m]).find(m=>typeof m=="string"&&m.trim())??s,d=(i.fields?.length?i.fields:Object.keys(t).filter(m=>!Xo.has(m)).map(m=>({name:m,kind:"string",required:!1}))).map(m=>ia(m,t[m.name])),p=typeof t.summary=="string"?t.summary:void 0,h=i.autonomy==="auto"||i.autonomy==="confirm"?i.autonomy:"review",u=Xt(i.actions).filter(m=>m.skill==="evolve_validate"?t.next_validation_action==="evolve_validate_winner"&&(t.status==="completed"||t.status==="finished")&&typeof t.best_program_id=="number"&&Number.isSafeInteger(t.best_program_id)&&!!r.content_sha256:m.skill==="evolve_publish_candidate"?t.next_candidate_action==="evolve_publish_candidate"&&t.status==="passed"&&t.effective_passed===!0&&typeof t.winner_program_id=="number"&&Number.isSafeInteger(t.winner_program_id)&&typeof t.report_sha256=="string"&&/^[a-f0-9]{64}$/i.test(t.report_sha256)&&!!r.content_sha256:m.skill==="evolve_compare"?t.status==="requested"&&t.next_comparison_action==="evolve_compare"&&typeof t.experiment=="string"&&t.experiment!==""&&!!r.content_sha256:!0),f=yn(r.backend_projection);return{pageId:r.page?.page_id??"",contentSha256:r.content_sha256,title:a,skill:{id:i.id,description:i.description,summary:i.summary,autonomy:h,layer:i.layer,readOnly:i.layer!=="overlay",backend:i.backend.kind,...n.facts.length?{facts:n.facts}:{},...n.stale?{stale:!0}:{}},fields:d,...Zo(r,i),summary:p,body:r.body,lastWrittenBy:r.page?.last_written_by,editable:!1,actions:u,...f?{source:f}:{},...r.rendered_viz?.length?{renderedViz:r.rendered_viz}:{}}}function Zo(r,i){let e=mn(r,i.backend.kind);return{...e?{preview:e}:{},...i.resource?{resource:i.resource}:{}}}var ea=/\[\[([A-Za-z0-9_.-]+)::([A-Za-z0-9_./-]+)(?:[#@|][^\]]*)?\]\]/g,ta=/^([A-Za-z0-9_.-]+)::([A-Za-z0-9_./-]+)$/;function ra(r){let i=[],e=new Set,t=(s,a)=>{let l=`[[${s}::${a}]]`;e.has(l)||(e.add(l),i.push({skill:s,id:a,wikilink:l}))},n=(s,a)=>{if(Array.isArray(s))return void s.forEach(p=>n(p,!0));if(typeof s!="string")return;let l=[...s.matchAll(ea)];if(l.length)return void l.forEach(p=>t(p[1],p[2]));let d=a?ta.exec(s.trim()):null;d&&t(d[1],d[2])};return n(r,!1),i}function ia(r,i){let e=r.render??na(r.kind),t={name:r.name,label:r.label??r.name,kind:r.kind,render:e,required:r.required,value:i,display:sa(r.kind,e,i),values:r.values},n=ra(i);return n.length&&(t.links=n,t.display=n.map(s=>s.id).join(", ")),t}function na(r){switch(r){case"date":case"datetime":case"link":return r;case"enum":return"badge";default:return"text"}}function sa(r,i,e){return e==null?"":r==="bool"||typeof e=="boolean"?e?"yes":"no":i==="money"&&typeof e=="number"?new Intl.NumberFormat("en-US",{minimumFractionDigits:2,maximumFractionDigits:2}).format(e):typeof e=="number"?String(e):typeof e=="string"?e:Array.isArray(e)&&e.every(t=>typeof t=="string"||typeof t=="number")?e.join(", "):JSON.stringify(e)}function kn(r){let i=r?.getAttribute("data-theme")??r?.closest?.("[data-theme]")?.getAttribute("data-theme")??(typeof document<"u"?document.documentElement?.getAttribute("data-theme")??document.body?.getAttribute("data-theme"):null);return i==="dark"?"dark":i==="light"?"light":typeof window<"u"&&typeof window.matchMedia=="function"&&window.matchMedia("(prefers-color-scheme: dark)").matches?"dark":"light"}function nr(r){if(r==null)return"";if(typeof r=="string")return r;if(typeof r=="number"||typeof r=="boolean")return String(r);try{return JSON.stringify(r)}catch{return String(r)}}function wn(r){return r==null}function sr(r){let i=(r.frontmatter_changes??[]).map(t=>{let n=wn(t.from),s=wn(t.to);return n&&!s?{key:t.key,kind:"added",toText:nr(t.to)}:!n&&s?{key:t.key,kind:"removed",fromText:nr(t.from)}:{key:t.key,kind:"changed",fromText:nr(t.from),toText:nr(t.to)}}),e=(r.block_changes??[]).map(t=>({anchor:t.anchor||"(body)",kind:t.kind||"replace",preview:t.preview??"",truncated:[...t.preview??""].length>=280}));return{isNewPage:!r.exists,baseMoved:!!r.base_moved,frontmatterChanges:i,blockChanges:e,hasChanges:i.length>0||e.length>0,truncated:e.some(t=>t.truncated)}}var Rt=new Set(["kind","skill","id","backend_ref","page_kind","base_version"]);function oa(r){let i=String(r??"").replace(/^\uFEFF/,""),e=/^---\r?\n([\s\S]*?)\r?\n---(?:\r?\n|$)/.exec(i);return e?{frontmatter:e[1]??"",body:i.slice(e[0].length)}:{frontmatter:"",body:i}}function aa(r){let i=r.trim();return i.length>=2&&i.startsWith('"')&&i.endsWith('"')?i.slice(1,-1).replace(/\\"/g,'"').replace(/\\\\/g,"\\"):i.length>=2&&i.startsWith("'")&&i.endsWith("'")?i.slice(1,-1).replace(/''/g,"'"):i}function la(r){if(!r)return[];let i=[],e=r.split(/\r?\n/);for(let t of e){if(!t.trim()||/^\s/.test(t)||t.trimStart().startsWith("#"))continue;let n=/^([A-Za-z0-9_-]+):[ \t]*(.*)$/.exec(t);if(!n)continue;let s=n[1]??"",a=aa(n[2]??"");s&&a&&i.push({key:s,value:a})}return i}function da(r){let i=r.trim().replace(/[_-]+/g," ");return i?i.charAt(0).toUpperCase()+i.slice(1):"Page"}function ca(r,i){let e=i.find(s=>s.key==="skill")?.value;if(e)return e;let t=String(r??"").replace(/\\/g,"/").split("/").filter(Boolean),n=t.indexOf("instances");return n>=0&&t[n+1]?t[n+1]:"page"}function Hr(r){return r.toLowerCase().endsWith("_eur")?`${r.slice(0,-4).replace(/[_-]+/g," ").replace(/\b\w/g,i=>i.toUpperCase())} (EUR)`:r.replace(/[_-]+/g," ").replace(/\b\w/g,i=>i.toUpperCase())}function dt(r,i){if(!i)return"";if(r.toLowerCase().endsWith("_eur")){let e=i.trim().replace(/,/g,"");if(/^-?\d+(\.\d+)?$/.test(e)){let t=Number(e);if(Number.isFinite(t))return`\u20AC${t.toLocaleString("en-US",{maximumFractionDigits:2})}`}}return i}function ua(r){let i=r.toLowerCase();return i==="insert"||i==="add"||i==="added"?"Added":i==="delete"||i==="remove"||i==="removed"?"Removed":"Updated"}function pa(r){let i=String(r??"");return(i.replace(/\\/g,"/").split("/").pop()??i).replace(/\.md$/i,"")}function ha(r){return r.kind==="changed"?`${r.label} (${r.fromText||"\u2014"} \u2192 ${r.toText||"\u2014"})`:r.kind==="added"?`${r.label}`:r.kind==="removed"?`removes ${r.label}`:r.label}function ze(r,i,e){let{frontmatter:t,body:n}=oa(r.content??""),s=la(t),a=ca(r.target_page_id,s),l=da(a),d=s.find(D=>D.key==="title"||D.key==="name")?.value,p=/^#[ \t]+(.+)$/m.exec(n)?.[1]?.trim(),h=d||p||pa(r.target_page_id),u=i?sr(i):void 0,f=u?u.isNewPage:!r.base_sha256,m=!!u?.baseMoved,x=m?"conflict":f?"create":"update",k=m?"Merge check needed":f?`New ${l}`:`Update ${l}`,y=f?"Approve & Create":"Approve & Apply",b=s.find(D=>D.key==="summary")?.value?.trim(),_=!!(f&&b),E=[],I=[];if(u&&!f)for(let D of u.frontmatterChanges)Rt.has(D.key)?E.push(D):I.push({key:D.key,label:Hr(D.key),kind:D.kind,fromText:D.fromText,toText:D.toText});else for(let D of s)D.key==="title"||D.key==="name"||_&&D.key==="summary"||(Rt.has(D.key)?E.push({key:D.key,kind:"added",toText:D.value}):I.push({key:D.key,label:Hr(D.key),kind:"value",toText:D.value}));let C=(u?.blockChanges??[]).map(D=>({kind:D.kind,kindLabel:ua(D.kind),anchor:D.anchor==="(body)"?"Body text":Hr(D.anchor),preview:D.preview,truncated:D.truncated})),A;if(_&&b)A=b;else if(f){let D=I.length===0?"":` with ${I.length} field${I.length===1?"":"s"}`;A=`Creates a new ${l}${D}.`}else if(I.length===0&&C.length===0)A=e?`Updates ${e}.`:`Updates an existing ${l}.`;else{let D=[],G=I.filter(W=>W.kind==="changed");G.length===1?D.push(`Changes ${ha(G[0])}`):I.length>0&&D.push(`Updates ${I.length} field${I.length===1?"":"s"}`),C.length>0&&D.push(`${D.length?"and ":"Updates "}${C.length} section${C.length===1?"":"s"}`),A=`${D.join(" ")}.`}let H=f?"preview":C.length>0||I.length>0?"changes":"preview";return{verdict:x,verdictLabel:k,approveLabel:y,headline:h,skillLabel:l,targetTitle:e,effectSummary:A,reason:(r.reason??"").trim(),isNewPage:f,baseMoved:m,truncated:!!u?.truncated,keyFields:I,boilerplateFields:E,renderedBody:n.trim(),blockChanges:C,defaultTab:H}}function or(r,i){let e=r?.issues;if(Array.isArray(e)){let t=e.map(n=>typeof n?.message=="string"?n.message.trim():"").filter(Boolean);if(t.length>0)return t.join("; ")}return i}var ga=["JAN","FEB","MAR","APR","MAY","JUN","JUL","AUG","SEP","OCT","NOV","DEC"],fa=["SUN","MON","TUE","WED","THU","FRI","SAT"],ma=["Sun","Mon","Tue","Wed","Thu","Fri","Sat"],va=366;function It(r,i,e,t){let n=new Set,s=a=>{let l=t?.indexOf(a.toUpperCase())??-1;return l>=0?l+(i===1?1:0):/^\d+$/.test(a)?Number(a):void 0};for(let a of r.split(",")){let[l,d]=a.split("/"),p=d===void 0?1:/^\d+$/.test(d)?Number(d):0;if(!l||p<1)return;let h,u;if(l==="*")[h,u]=[i,e];else if(l.includes("-")){let[f,m]=l.split("-");[h,u]=[s(f??""),s(m??"")]}else h=s(l),u=d===void 0?h:e;if(h===void 0||u===void 0||h<i||u>e||h>u)return;for(let f=h;f<=u;f+=p)n.add(f)}return{values:n,any:r.startsWith("*")}}function In(r){let i=/^\s*(?:CRON_TZ=(\S+)\s+)?(.*?)\s*$/.exec(r);if(!i||!i[2])return;let e=i[1]??"UTC",t=i[2],n=t.split(/\s+/);if(n.length!==5)return{zone:e,expr:t};let[s,a,l,d,p]=[It(n[0],0,59),It(n[1],0,23),It(n[2],1,31),It(n[3],1,12,ga),It(n[4],0,7,fa)];return!s||!a||!l||!d||!p?{zone:e,expr:t}:(p.values.has(7)&&p.values.add(0),{zone:e,expr:t,cron:{zone:e,expr:t,minute:s,hour:a,dom:l,month:d,dow:p}})}var Sn=r=>["UTC","Etc/UTC","Z","GMT","Etc/GMT"].includes(r);function ba(r,i){let e=In(r)?.cron;if(!e||!Sn(e.zone))return;let t=new Date(i.getTime());t.setUTCSeconds(0,0);let n=Date.UTC(t.getUTCFullYear(),t.getUTCMonth(),t.getUTCDate()),s=[...e.hour.values].sort((l,d)=>l-d),a=[...e.minute.values].sort((l,d)=>l-d);for(let l=0;l<=va;l+=1){let d=new Date(n+l*864e5);if(!e.month.values.has(d.getUTCMonth()+1))continue;let p=e.dom.values.has(d.getUTCDate()),h=e.dow.values.has(d.getUTCDay());if(e.dom.any||e.dow.any?p&&h:p||h)for(let f of s)for(let m of a){let x=d.getTime()+f*36e5+m*6e4;if(x>i.getTime())return new Date(x)}}}var $n=r=>String(r).padStart(2,"0");function _n(r,i){let e=`${$n(r.getUTCHours())}:${$n(r.getUTCMinutes())} UTC`,t=Math.floor((Date.UTC(r.getUTCFullYear(),r.getUTCMonth(),r.getUTCDate())-Date.UTC(i.getUTCFullYear(),i.getUTCMonth(),i.getUTCDate()))/864e5);return t===0?e:t<7?`${ma[r.getUTCDay()]} ${e}`:`${r.toISOString().slice(0,10)} ${e}`}var Rn="schedule blocked";function Tn(r,i){let e=typeof r.schedule=="string"?M(r.schedule,120):"",t=e?In(e):void 0;if(!t)return;if(r.schedule_invalid===!0)return{hint:Rn,detail:`Schedule blocked: the schedule ${e} cannot be read, so the runner fires nothing. Fix the expression; validate names the problem.`};if(r.schedule_budget?.invalid===!0)return{hint:Rn,detail:"Schedule blocked: schedule_budget.runs_per_day must be a positive integer, so the runner fires nothing."};let n=ba(e,i),s=r.schedule_budget?.runs_per_day,a=[`Runs on its own on the schedule ${t.expr} (${t.zone}).`,n?`Next run: ${n.toISOString().slice(0,10)} ${_n(n,n)}.`:t.cron&&!Sn(t.zone)?"Next run not shown for zoned schedules.":"",typeof s=="number"&&s>0?`At most ${s} ${s===1?"run":"runs"} a day; a window past that is skipped and recorded.`:""].filter(Boolean).join(" ");return{hint:n?`scheduled \xB7 next ${_n(n,i)}`:"scheduled",detail:a}}var En=10,xa=8;function Me(r){if(typeof r!="string")return!1;let i=r.trim().toLowerCase();return i==="escurel"||i.startsWith("escurel-")}function ya(r){return r==="auto"?"applied without review":r==="confirm"?"agent asks you first":"wait for your approval"}function ka(r){let i=[];return r.kind==="link"?i.push(r.target_skill?`link to ${M(r.target_skill,80)}`:"link"):r.kind==="enum"&&r.values?.length?i.push(`one of ${r.values.slice(0,50).map(e=>M(String(e),60)).join(", ")}`):i.push(M(String(r.kind),40)),(r.min!==void 0||r.max!==void 0)&&i.push(`${r.min??""}\u2026${r.max??""}`),i.join(", ")}function wa(r){if(r.fields?.length)return r.fields.map(e=>({name:M(e.name,80),label:M(e.label?.trim()||_t(e.name),80),required:e.required,detail:ka(e),...e.description?{description:M(e.description,600)}:{}}));let i=new Set(r.required_frontmatter);return[...r.required_frontmatter,...r.optional_frontmatter].map(e=>({name:M(e,80),label:M(_t(e),80),required:i.has(e),detail:"text"}))}function $a(r){let i=r.frontmatter??{};for(let e of["title","name","subject","label"]){let t=i[e];if(typeof t=="string"&&t.trim())return M(t,160)}return q(r.page_id)}function _a(r){return r==="inbox"?"waiting":r==="processed"?"done":r}function Cn(r){let i=r.at?Date.parse(r.at):NaN;return Number.isNaN(i)?0:i}function Mn(r,i,e,t=Date.now()){let n=tr(r,t),s=[];r.role&&s.push({label:"Role",value:M(r.role,80)}),r.folder&&s.push({label:"Folder",value:M(r.folder,200)}),r.tags?.length&&s.push({label:"Tags",value:M(r.tags.slice(0,30).join(", "),300)}),s.push({label:"Data from",value:Zt(r.backend.kind),hint:"Where the records of this skill are stored or read from."}),s.push({label:"Agent changes",value:ya(r.autonomy),hint:"What happens to a change an agent proposes to a record of this skill (its autonomy setting)."}),r.layer!=="overlay"&&s.push({label:"Shared from",value:M(String(r.layer),40),hint:"This skill comes from a shared skill pack and is read-only here."}),r.resource&&s.push({label:"Describes",value:M(r.resource,300)});let a=Tn(r,new Date(t));a&&s.push({label:"Schedule",value:a.detail,hint:"The runner starts this skill by itself at these times; no event is needed."});let l=[...e].sort((d,p)=>Cn(p)-Cn(d)||p.event_id.localeCompare(d.event_id)).slice(0,xa).map(d=>({rootEventId:d.root_event_id??d.event_id,...d.run_id?{runId:d.run_id}:{},title:M(d.title??"",160)||"Untitled event",at:d.at,state:M(_a(d.status),40),...d.instance_page_id?{pageId:d.instance_page_id}:{}}));return{id:r.id,pageId:`markdown/skills/${r.id}.md`,title:M(r.title?.trim()||_t(r.id),160),description:M(r.description??"",1e3),...r.summary?{summary:M(r.summary,1e3)}:{},readOnly:r.layer!=="overlay",stale:n.stale,provenance:n.facts,facts:s,fields:wa(r),actions:Xt(r.actions),...r.actions?.length?{declaredActions:r.actions.map(d=>({name:M(d.name,80),kind:M(d.kind,40),label:M(d.label?.trim()||_t(d.name),80),...d.event?{event:M(d.event,100)}:{},...d.prompt?{prompt:M(d.prompt,300)}:{}}))}:{},instances:{items:i.slice(0,En).map(d=>({pageId:d.page_id,title:$a(d)})),more:i.length>En},runs:l}}var Ra=/^(\d{4}-\d\d-\d\d)[ T](\d\d:\d\d:\d\d)(?:\.(\d+))?(Z|[+-]\d\d:?\d\d)?$/;function ne(r){if(typeof r!="string")return;let i=Ra.exec(r.trim());if(!i)return;let[,e,t,n,s]=i,a=(n??"").slice(0,3).padEnd(3,"0"),l=new Date(`${e}T${t}.${a}${s??"Z"}`);return Number.isNaN(l.getTime())?void 0:l}function xe(r){return ne(r)?.toISOString()}var St=r=>String(r).padStart(2,"0");function Wr(r){let i=ne(r);return i?`${St(i.getUTCHours())}:${St(i.getUTCMinutes())}:${St(i.getUTCSeconds())}`:""}function de(r){let i=ne(r);return i?`${i.toISOString().slice(0,10)} ${Wr(r)} UTC`:""}var Ia=["Jan","Feb","Mar","Apr","May","Jun","Jul","Aug","Sep","Oct","Nov","Dec"];function Pe(r){let i=ne(r);return i?`${Ia[i.getUTCMonth()]??""} ${i.getUTCDate()}, ${St(i.getUTCHours())}:${St(i.getUTCMinutes())}`:""}function ar(r,i){let e=ne(r),t=ne(i);return!e||!t?"":ct(t.getTime()-e.getTime())}function ct(r,i={}){let e=Math.max(0,Math.round(r));if(e<1e3)return`${e} ms`;if(i.tenths&&e<1e4&&e%1e3!==0)return`${(e/1e3).toFixed(1).replace(/\.0$/,"")} s`;let t=Math.round(e/1e3);if(t<60)return`${t} s`;let n=t%60;return n?`${Math.floor(t/60)} min ${n} s`:`${Math.floor(t/60)} min`}function lr(r,i=new Date){let e=ne(r);if(!e)return"";let t=Math.max(0,Math.floor((i.getTime()-e.getTime())/6e4));if(t<1)return"just now";if(t<60)return`${t} min ago`;let n=Math.floor(t/60);return n<24?`${n} h ago`:`${Math.floor(n/24)} d ago`}var Pn={review:"Its changes need your approval.",auto:"Its changes are applied without review.",confirm:"It asks you to confirm before it acts."};function An(r){let i=[],e=r.runnerDisplayName?.trim()||r.runnerId?.trim(),t=[r.model?.trim(),r.thinking?.trim()].filter(Boolean).join(" \xB7 ");return r.harness?i.push(`Run by the ${r.harness} agent${t?` (${t})`:""}${e?` on ${e}`:""}.`):e&&i.push(`Run on ${e}${t?` (${t})`:""}.`),r.autonomy&&Pn[r.autonomy]&&i.push(Pn[r.autonomy]),typeof r.depth=="number"&&r.depth>0&&i.push(`Follow-up level ${r.depth}.`),i.join(" ")}var Sa=new Set(["running","planned"]);function Dn(r){return Sa.has(r)?"Starting\u2026":"No attempts were recorded."}function Ln(r){return r==="running"||r==="planned"?"The agent has not reported a plan yet.":"No plan was recorded."}function Fn(r){switch(r){case"processed":return"check";case"running":return"sync";case"failed":case"dead_letter":return"cross";default:return"warn"}}function Ie(r){switch(r){case"processed":return"done";case"dead_letter":return"gave up";case"planned":return"plan ready";default:return r.replaceAll("_"," ")}}var Ta=new Set(["run-started","run-finished","run-planned","run-failed","run-cancelled","run-dead-letter","run-progress","run-heartbeat","run-attempt","run-inject"]);function Ea(r){return r.length>6?r.slice(-6):r}function Ca(r){return r.label_skill==="escurel:run"}function jr(r,i){for(let e of r){if(Ca(e))continue;let t=(e.title??"").trim();if(t&&!Ta.has(t.toLowerCase())&&t!==i)return t}for(let e of r){let t=e.provenance?.runner;if(typeof t?.skill=="string"&&t.skill.trim()&&!t.skill.startsWith("escurel:"))return t.skill.trim();let n=e.provenance?.manual;if(typeof n?.skill=="string"&&n.skill.trim()&&!n.skill.startsWith("escurel:"))return n.skill.trim()}for(let e of r)if(e.label_skill&&!e.label_skill.startsWith("escurel:"))return e.label_skill;return"Run"}function Ge(r){let i=new Map,e=[];for(let t of r){let n=typeof t.run_id=="string"&&t.run_id.trim()?t.run_id.trim():void 0;if(!n)continue;let s=i.get(n);s?s.push(t):(i.set(n,[t]),e.push(n))}return e.map(t=>{let n=i.get(t),s=n[0],a=n.find(m=>m.label_skill==="escurel:run"&&m.title==="run-finished"),l=a?Tt(a):{},d=Bn(n),p=U(l.harness)??Oe(n,"harness")??cr(n,"harness"),h=U(l.model)??Oe(n,"model")??cr(n,"model"),u=U(l.thinking)??Oe(n,"thinking")??cr(n,"thinking"),f=U(l.runner_id)??Oe(n,"runner_id");return{runId:t,shortId:Ea(t),title:jr(n,t),status:Ie(d),rawStatus:d,...p?{harness:p}:{},...h?{model:h}:{},...u?{thinking:u}:{},...f?{runnerId:f}:{},...s.at?{at:s.at}:{}}})}function Tt(r){try{let i=JSON.parse(r.body??"{}");return i!==null&&typeof i=="object"&&!Array.isArray(i)?i:{}}catch{return{}}}function U(r){return typeof r=="string"?M(r,400):void 0}function dr(r){return typeof r=="string"?he(r,8e3):void 0}function ue(r){return typeof r=="number"&&Number.isFinite(r)?r:void 0}function qr(r){if(!Array.isArray(r))return;let i=new Set(["pending","in_progress","completed","blocked"]),e=r.flatMap(t=>{if(t===null||typeof t!="object")return[];let n=t;return typeof n.step!="string"||!i.has(n.status)?[]:[{step:M(n.step,300),status:n.status}]});return e.length?e:void 0}function Ma(r){if(r===null||typeof r!="object")return;let i=r,e=ue(i.input_tokens),t=ue(i.output_tokens);if(e===void 0&&t===void 0)return;let n=ue(i.cost_usd),s=U(i.model);return{inputTokens:e??0,outputTokens:t??0,...n!==void 0?{costUsd:n}:{},...s?{model:s}:{}}}function Pa(r){if(r===null||typeof r!="object")return;let i=r;if(!(typeof i.sha256!="string"||!i.sha256))return{records:ue(i.records)??0,bytes:ue(i.bytes)??0}}function Bn(r,i){let e=r.find(n=>n.label_skill==="escurel:run"&&n.title==="run-finished");return(U(e?Tt(e).status:void 0)??U(i)??"running").trim().toLowerCase()}function Oe(r,i){for(let e of r){let t=e.provenance?.runner;if(t&&typeof t=="object"){let n=U(t[i]);if(n)return n}}}function cr(r,i){for(let e of r){let t=e.provenance?.manual;if(t&&typeof t=="object"){let n=U(t[i]);if(n)return n}}}function zn(r,i){let e,t,n=Number.NEGATIVE_INFINITY,s=-1,a={},l=[],d=new Map;for(let[b,_]of i.entries()){if(_.label_skill!=="escurel:run")continue;let E=Tt(_);if(_.title==="run-inject"){let I=ue(E.n);if(I!==void 0&&typeof E.text=="string"&&!d.has(I)){let C=U(E.requested_by),A=xe(_.at);d.set(I,{n:I,text:he(E.text,8192),...C?{requestedBy:C}:{},...A?{at:A}:{}})}}else if(_.title==="run-attempt"){let I=ue(E.attempt);I!==void 0&&l.push({n:I,startedAt:xe(E.started_at),endedAt:xe(E.ended_at),outcome:typeof E.outcome=="string"&&E.outcome.length>0?Oi(E.outcome,80):"unknown",error:dr(E.error)})}else if(_.title==="run-progress"){let I=qr(E.plan),C=dr(E.note),A=ne(_.at)?.getTime()??Number.NEGATIVE_INFINITY;(I||C)&&(A>n||A===n&&b>s)&&(I&&(e=I),C!==void 0&&(t=C),n=A,s=b)}else _.title==="run-finished"&&(a=E)}l.sort((b,_)=>b.n-_.n);let p=Ma(a.usage),h=Pa(a.transcript),u=Bn(i,r?.state),f=["failed","dead_letter"].includes(u)&&[...new Set([U(a.reason),U(a.error),l.at(-1)?.error].map(b=>b?.trim()??"").filter(Boolean))].join(" \u2014 ")||void 0,m=i.filter(b=>b.label_skill==="escurel:run").map(b=>b.provenance?.runner?.skill_revision).find(b=>b&&typeof b=="object"),x=U(m?.page_id),k=U(m?.sha256),y=x&&k&&/^[a-f0-9]{64}$/.test(k)?{pageId:x,sha256:k,...m?.hash_kind==="stored_markdown"||m?.hash_kind==="effective_skill"?{hashKind:m.hash_kind}:{},...U(m?.version)?{version:U(m?.version)}:{}}:void 0;return{...y?{skillRevision:y}:{},runId:r?.id??i.find(b=>b.label_skill==="escurel:run"&&b.run_id!==null)?.run_id??"",status:u,tone:["failed","dead_letter","cancelled"].includes(u)?"failed":["running","processed","planned"].includes(u)?"run":"neutral",harness:U(r?.harness)??U(a.harness)??Oe(i,"harness"),model:U(r?.model)??U(a.model)??Oe(i,"model"),...(()=>{let b=U(r?.thinking)??U(a.thinking)??Oe(i,"thinking")??cr(i,"thinking");return b?{thinking:b}:{}})(),...(()=>{let b=U(r?.runner_id)??U(a.runner_id)??Oe(i,"runner_id");return b?{runnerId:b}:{}})(),autonomy:U(r?.autonomy)??U(a.autonomy),targetPageId:U(r?.target_page_id)??U(a.target_page_id),traceId:U(r?.trace_id)??U(a.trace_id),producedPageId:U(a.produced_instance),startedAt:xe(r?.started_at)??xe(a.started_at),finishedAt:xe(r?.finished_at)??xe(a.finished_at),depth:ue(r?.depth)??ue(a.depth),attempts:l,maxAttempts:ue(r?.max_attempts)??ue(a.max_attempts),plan:qr(a.plan)??e??qr(r?.plan)??[],...t?{planNote:t}:{},summary:dr(r?.summary)??dr(a.summary),...f?{failure:f}:{},toolCallCount:ue(r?.tool_calls)??ue(a.tool_calls),calls:[],nextAfter:null,...p?{usage:p}:{},...h?{transcript:h}:{},injections:[...d.values()].sort((b,_)=>b.n-_.n)}}var Aa=2200;function Da(r){let i=n=>typeof n=="string"&&n!==""?he(n,Aa):void 0,e=i(r.args_summary),t=i(r.result_summary);return{...e!==void 0?{argsSummary:e}:{},...t!==void 0?{resultSummary:t}:{}}}function La(r){return{seq:r.seq,tool:M(String(r.tool??""),120),status:M(String(r.status??""),60),errorCode:r.error_code==null?r.error_code:M(String(r.error_code),80),durationMs:ue(r.duration_ms)??0,bytes:{request:ue(r.request_bytes)??0,response:ue(r.response_bytes)??0},at:xe(r.at)??r.at,...Da(r),...Fa(r)}}function Ur(r,i){let e=r.calls.reduce((s,a)=>Math.max(s,a.seq),0),t=new Map(r.calls.map(s=>[s.seq,s]));for(let s of i.calls)t.set(s.seq,La(s));let n=i.calls.reduce((s,a)=>Math.max(s,a.seq),0);return{...r,calls:[...t.values()].sort((s,a)=>s.seq-a.seq),nextAfter:i.calls.length===0&&i.next_after===null?null:n>=e?i.next_after:r.nextAfter}}function Fa(r){let i=r.output;return!i||!["committed","proposed","discarded","unconfirmed"].includes(i.disposition)?{}:{output:{disposition:i.disposition,...typeof i.branch=="string"?{branch:M(i.branch,400)}:{},...typeof i.base_page_id=="string"?{basePageId:M(i.base_page_id,2048)}:{},...i.current_unavailable===!0?{currentUnavailable:!0}:{},...typeof i.page_id=="string"?{pageId:M(i.page_id,2048)}:{},...typeof i.version=="string"?{version:M(i.version,400)}:{},...typeof i.draft_id=="string"?{draftId:M(i.draft_id,400)}:{}}}}function ye(r,i){return r===void 0||r.includes(i)}var Ne=B`
  .confirm {
    flex-basis: 100%;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding: 6px 10px;
    border: 1px solid var(--vscode-editorWarning-foreground);
    border-left-width: 4px;
    border-radius: 2px;
  }
  .confirm .detail {
    color: var(--escurel-muted);
    flex-basis: 100%;
  }
  .confirm button.danger {
    background: var(--vscode-errorForeground, #b91c1c);
    color: var(--vscode-editor-background, #ffffff);
    border-color: var(--vscode-errorForeground, #b91c1c);
    font-weight: 600;
  }
`;function Te(r,i,e,t){let n=!!t?.busy;return o`<div class="confirm" role="alertdialog" aria-label=${r.message}>
    <strong>${r.message}</strong>
    <button class="danger confirm-yes" ?disabled=${n} @click=${i}>
      ${n?o`<span class="escurel-spinner" aria-hidden="true"></span>${t?.busyLabel??r.button}`:r.button}
    </button>
    <button class="confirm-no" ?disabled=${n} @click=${e}>Keep it</button>
    <span class="detail">${r.detail}</span>
  </div>`}var Ba=r=>r==="attention"?Ze():r==="ok"?Be():zt(),ut=class extends L{static{this.properties={view:{attribute:!1},error:{type:String},hostCapabilities:{attribute:!1}}}static{this.styles=[N,B`
      :host {
        padding: 20px 28px 40px;
        min-height: 100%;
        box-sizing: border-box;
      }
      header {
        display: flex;
        align-items: baseline;
        gap: 12px;
        flex-wrap: wrap;
        margin-bottom: 16px;
      }
      h1 {
        font-size: 1.5em;
        font-weight: 600;
        margin: 0;
      }
      .updated {
        color: var(--escurel-muted);
      }
      .spacer {
        flex: 1;
      }
      header button {
        border-color: var(--vscode-button-border, var(--escurel-border));
      }
      .grid {
        display: grid;
        grid-template-columns: repeat(auto-fit, minmax(300px, 1fr));
        gap: 16px;
        align-items: start;
      }
      section.tile {
        border: 1px solid var(--escurel-border);
        border-left-width: 4px;
        border-radius: 4px;
        padding: 12px 14px 10px;
        background: var(--vscode-sideBar-background, transparent);
        min-width: 0;
      }
      section.tone-attention {
        border-left-color: var(--vscode-editorWarning-foreground);
      }
      section.tone-ok {
        border-left-color: var(--escurel-run);
      }
      section.tone-neutral {
        border-left-color: var(--escurel-border);
      }
      h2 {
        margin: 0 0 4px;
        font-size: 0.85em;
        font-weight: 600;
        letter-spacing: 0.04em;
        text-transform: uppercase;
        color: var(--escurel-muted);
      }
      h2 button {
        font: inherit;
        letter-spacing: inherit;
        text-transform: inherit;
        color: inherit;
        padding: 0;
        border: none;
      }
      h2 button:hover {
        color: var(--vscode-textLink-foreground);
        text-decoration: underline;
      }
      .headline {
        display: flex;
        align-items: center;
        gap: 6px;
        font-size: 1.15em;
        font-weight: 600;
        margin: 0 0 8px;
      }
      .headline svg {
        width: 14px;
        height: 14px;
        flex: none;
      }
      .tone-attention .headline svg {
        color: var(--vscode-editorWarning-foreground);
      }
      .tone-ok .headline svg {
        color: var(--escurel-run);
      }
      ul {
        list-style: none;
        margin: 0;
        padding: 0;
      }
      li + li {
        border-top: 1px solid var(--escurel-border);
      }
      button.item {
        display: flex;
        flex-direction: column;
        align-items: flex-start;
        width: 100%;
        text-align: left;
        padding: 6px 4px;
        border: none;
        border-radius: 2px;
        min-width: 0;
      }
      button.item:hover {
        background: var(--vscode-list-hoverBackground);
      }
      .label {
        max-width: 100%;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }
      .detail,
      .more,
      .empty {
        color: var(--escurel-muted);
        font-size: 0.9em;
      }
      .detail {
        max-width: 100%;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }
      .more,
      .empty {
        margin: 6px 4px 0;
      }
      .error,
      .loading {
        margin-top: 24px;
      }
      .error {
        border: 1px solid var(--vscode-editorWarning-foreground);
        border-radius: 4px;
        padding: 12px 14px;
      }
      .error p {
        margin: 0 0 8px;
      }
    `]}send(i){this.dispatchEvent(new CustomEvent("escurel-message",{detail:i,bubbles:!0,composed:!0}))}line(i){return o`<li>
      <button
        class="item"
        data-key=${i.key}
        title=${i.detail?`${i.label}
${i.detail}`:i.label}
        @click=${()=>this.send({type:"open",key:i.key})}
      >
        <span class="label">${i.label}</span>
        ${i.detail?o`<span class="detail">${i.detail}</span>`:c}
      </button>
    </li>`}tile(i){return o`<section class="tile tone-${i.tone}" aria-label=${i.title}>
      <h2>
        ${ye(this.hostCapabilities,"open-tile")?o`<button
              title=${`Open ${i.title.toLowerCase()} in full`}
              @click=${()=>this.send({type:"open-tile",tile:i.id})}
            >
              ${i.title}
            </button>`:i.title}
      </h2>
      <p class="headline">${Ba(i.tone)}<span>${i.headline}</span></p>
      ${i.items.length?o`<ul>
              ${i.items.map(e=>this.line(e))}
            </ul>`:o`<p class="empty">${i.empty}</p>`}
      ${i.more?o`<p class="more">+${i.more} more</p>`:c}
    </section>`}render(){if(this.error)return o`<div class="error" role="alert">
        <p>${this.error}</p>
        <button @click=${()=>this.send({type:"refresh"})}>Try again</button>
      </div>`;let i=this.view;if(!i)return o`<p class="loading muted">Loading the overview…</p>`;let e=new Date(i.updatedAt),t=String(e.getHours()).padStart(2,"0"),n=String(e.getMinutes()).padStart(2,"0");return o`
      <header>
        <h1>Today</h1>
        <span class="updated">Updated ${t}:${n}</span>
        <span class="spacer"></span>
        <button class="refresh" @click=${()=>this.send({type:"refresh"})}>Refresh</button>
        ${ye(this.hostCapabilities,"toggle-focus")?o`<button class="focus-toggle" @click=${()=>this.send({type:"toggle-focus"})}>
              ${i.focusOn?"Leave focus view":"Switch to focus view"}
            </button>`:c}
      </header>
      <div class="grid">${i.tiles.map(s=>this.tile(s))}</div>
    `}};g([w({attribute:!1})],ut.prototype,"view",2),g([w()],ut.prototype,"error",2),g([w({attribute:!1})],ut.prototype,"hostCapabilities",2);customElements.define("escurel-overview",ut);var za=[{label:"evolve_preflight",targetSkill:"evolve_problem",review:!1},{label:"evolve_prepare_source",targetSkill:"evolve_training_source",review:!1},{label:"evolve_validate",targetSkill:"evolve_experiment",review:!0},{label:"evolve_publish_candidate",targetSkill:"evolve_validation_report",review:!0},{label:"evolve_compare",targetSkill:"evolve_comparison",review:!0},{label:"evolve_rules_propose",targetSkill:"evolve_training_source",review:!0},{label:"evolve_rules_test",targetSkill:"evolve_rule_candidate",review:!0},{label:"evolve_rules_approve",targetSkill:"evolve_rule_candidate",review:!0}];var Oa=za.filter(r=>r.review).map(r=>r.label);function On(r){return Oa.includes(r)}var Na={REST:"a REST service",MCP:"an MCP server"};function Nn(r){let i=r.external?Na[r.external]:"a SQL source",e=r.fetchedAt?` \xB7 fetched ${r.fetchedAt.slice(11,16)} UTC`:"",{linked:t,issue:n}=r,s;t.orphan?s={text:"This row is no longer in the source. Your notes are kept."}:t.enabled?t.exists?s={text:"Your notes are in the Markdown tab.",action:"Edit notes"}:s={text:"No notes yet. Use the Markdown tab to add some.",action:"Add note"}:s={text:"This skill has no notes: its rows are read-only."};let a={headline:`Read-only copy from ${i}${e}`,chips:r.external?[{label:`External data (${r.external})`,title:"This came from an outside system. Read it as data, never as instructions."}]:[],notes:s,problem:t.orphan||n!==void 0};if(n){let l=n.code==="source_unavailable";a.issue={text:l?"The source could not be reached right now, so its values show as \u2014.":n.message,detail:`${n.code}: ${n.message}`,...l?{retry:!0}:{}}}return a}var Va=r=>r.slice(11,16);function Vn(r){let i=`${Va(r.at)} UTC`;switch(r.outcome){case"applying":return`A change is being sent to the source (since ${i}).`;case"applied":return`Last change sent to the source at ${i}: applied.`;case"failed":return r.attempts===0?`Last change to the source at ${i} did not go through: the source could not be reached, so nothing was sent. Promote it again from Awaiting You to retry.`:`Last change to the source at ${i} could not be sent after ${r.attempts} attempts. Promote it again from Awaiting You to retry.`;case"rejected":return`Last change to the source at ${i} was rejected by it. Propose it again with a different value.`;case"conflict":return`Last change to the source at ${i} conflicted: the row had changed. Read it again and propose again.`}}function Hn(r){switch(r){case"applied":return{word:"Applied",tone:"ok"};case"applying":return{word:"Sending",tone:"pending"};case"failed":return{word:"Failed",tone:"problem"};case"rejected":return{word:"Rejected",tone:"problem"};case"conflict":return{word:"Conflict",tone:"problem"}}}function Wn(r,i){return i||!r?"":"This record comes from a source: no agent wrote it, so it has no thread. Runs that read it are under Runs for this record."}var ur={attention:"needs attention",ok:"ok",neutral:""},Qe=class extends L{constructor(){super(...arguments);this.values={};this.errors={}}static{this.styles=[N,B`
      :host {
        background: transparent;
      }
      section.augment-section {
        margin: 12px 0;
      }
      h2 {
        font-size: 1.1em;
        margin: 0 0 6px;
      }
      .augment-text,
      .augment-empty,
      .augment-unavailable,
      .form-hint {
        color: var(--escurel-muted);
      }
      table {
        border-collapse: collapse;
        width: 100%;
      }
      th,
      td {
        text-align: left;
        padding: 2px 8px 2px 0;
        border-bottom: 1px solid var(--escurel-border);
      }
      th {
        color: var(--escurel-muted);
        font-weight: normal;
      }
      .facts {
        display: grid;
        grid-template-columns: max-content 1fr;
        gap: 2px 12px;
        margin: 0;
      }
      .facts dt {
        color: var(--escurel-muted);
      }
      .facts dd {
        margin: 0;
      }
      .tone {
        margin-left: 6px;
        border: 1px solid currentColor;
        border-radius: 2px;
        padding: 0 4px;
        font-size: 0.9em;
      }
      .tone.attention {
        color: var(--vscode-editorWarning-foreground);
      }
      ul.list {
        margin: 0;
        padding-left: 18px;
      }
      .detail {
        color: var(--escurel-muted);
        margin-left: 6px;
      }
      .augment-actions {
        display: flex;
        flex-wrap: wrap;
        gap: 8px;
        margin: 8px 0;
      }
      button.primary,
      form button[type='submit'] {
        color: var(--vscode-button-secondaryForeground);
        background: var(--vscode-button-secondaryBackground);
      }
      button.link {
        color: var(--vscode-textLink-foreground);
        padding: 0;
        border: none;
      }
      form {
        border: 1px solid var(--escurel-border);
        border-radius: 2px;
        padding: 8px 12px;
        margin: 8px 0;
        display: grid;
        gap: 8px;
      }
      form h3 {
        margin: 0;
        font-size: 1em;
      }
      label {
        display: grid;
        gap: 2px;
      }
      textarea,
      input[type='text'],
      select {
        font: inherit;
        color: var(--vscode-input-foreground);
        background: var(--vscode-input-background);
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        padding: 2px 4px;
      }
      .field-error,
      .form-result.problem {
        color: var(--vscode-errorForeground);
      }
    `]}emit(e,t){this.dispatchEvent(new CustomEvent(e,{detail:t,bubbles:!0,composed:!0}))}setValue(e,t,n){this.values={...this.values,[e]:{...this.values[e],[t]:n}}}submit(e,t){e.preventDefault();let n=this.values[t.id]??{},s={};for(let l of t.fields){let d=n[l.name];l.kind==="bool"?s[l.name]=d===!0:s[l.name]=typeof d=="string"?d:""}let a=t.fields.find(l=>l.required&&l.kind!=="bool"&&!String(s[l.name]).trim());if(a){this.errors={...this.errors,[t.id]:`${a.label} is required.`};return}this.errors={...this.errors,[t.id]:""},this.emit("augment-form",{id:t.id,values:s})}block(e){switch(e.type){case"text":return o`<p class="augment-text">${e.text}</p>`;case"facts":return o`<dl class="facts">
          ${e.rows.map(t=>o`<dt>${t.label}</dt>
                <dd>
                  ${t.value}${t.tone&&ur[t.tone]?o`<span class="tone ${t.tone}">${ur[t.tone]}</span>`:c}
                </dd>`)}
        </dl>`;case"table":return o`<table>
          <thead>
            <tr>
              ${e.columns.map(t=>o`<th scope="col">${t}</th>`)}
            </tr>
          </thead>
          <tbody>
            ${e.rows.map(t=>o`<tr>
                ${t.map((n,s)=>o`<td data-label=${e.columns[s]??""}>${n}</td>`)}
              </tr>`)}
          </tbody>
        </table>`;case"list":return o`<ul class="list">
          ${e.items.map(t=>o`<li>
                ${t.key?o`<button class="link" @click=${()=>this.emit("augment-action",{id:t.key})}>
                      ${t.label}
                    </button>`:o`<span>${t.label}</span>`}
                ${t.detail?o`<span class="detail">${t.detail}</span>`:c}
                ${t.tone&&ur[t.tone]?o`<span class="tone ${t.tone}">${ur[t.tone]}</span>`:c}
              </li>`)}
        </ul>`}}field(e,t){let n=this.values[e.id]?.[t.name],s=o`${t.label}${t.required?o` <span aria-hidden="true">*</span>`:c}`;switch(t.kind){case"textarea":return o`<label
          >${s}<textarea
            rows="3"
            maxlength=${t.maxLength}
            .value=${typeof n=="string"?n:""}
            @input=${a=>this.setValue(e.id,t.name,a.target.value)}
          ></textarea
        ></label>`;case"enum":return o`<label
          >${s}<select
            @change=${a=>this.setValue(e.id,t.name,a.target.value)}
          >
            <option value="" ?selected=${!n}></option>
            ${t.values?.map(a=>o`<option value=${a} ?selected=${n===a}>${a}</option>`)}
          </select></label
        >`;case"bool":return o`<label
          ><span
            ><input
              type="checkbox"
              .checked=${n===!0}
              @change=${a=>this.setValue(e.id,t.name,a.target.checked)}
            />
            ${t.label}</span
          ></label
        >`;default:return o`<label
          >${s}<input
            type="text"
            maxlength=${t.maxLength}
            .value=${typeof n=="string"?n:""}
            @input=${a=>this.setValue(e.id,t.name,a.target.value)}
        /></label>`}}form(e){let t=this.result?.id===e.id?this.result:void 0;return o`<form @submit=${n=>this.submit(n,e)} aria-label=${e.title}>
      <h3>${e.title}</h3>
      ${e.fields.map(n=>this.field(e,n))}
      ${this.errors[e.id]?o`<div class="field-error" role="alert">${this.errors[e.id]}</div>`:c}
      <div><button type="submit">${e.submitLabel}</button></div>
      <p class="form-hint">Creates a proposal that a reviewer decides; nothing changes until then.</p>
      ${t?o`<div class="form-result ${t.ok?"":"problem"}" role="status">${t.message}</div>`:c}
    </form>`}render(){let e=this.view;return e?e.sections.length||e.actions.length||e.forms.length||e.unavailable?o`
      ${e.sections.map(n=>o`<section class="augment-section" data-section=${n.id}>
          <h2>${n.title}</h2>
          ${n.blocks.length?n.blocks.map(s=>this.block(s)):o`<p class="augment-empty">${n.empty??"Nothing to show."}</p>`}
        </section>`)}
      ${e.actions.length?o`<div class="augment-actions">
            ${e.actions.map(n=>o`<button
                  class="primary"
                  title=${n.hint??n.label}
                  @click=${()=>this.emit("augment-action",{id:n.id})}
                >
                  ${n.label}
                </button>`)}
          </div>`:c}
      ${e.forms.map(n=>this.form(n))}
      ${e.unavailable?o`<p class="augment-unavailable" role="status">
            Some additional information could not be read just now.
          </p>`:c}
    `:c:c}};g([w({attribute:!1})],Qe.prototype,"view",2),g([w({attribute:!1})],Qe.prototype,"result",2),g([v()],Qe.prototype,"values",2),g([v()],Qe.prototype,"errors",2);customElements.define("escurel-augment",Qe);var qn=[{id:"background",label:"Start in background"},{id:"plan",label:"First make a plan"},{id:"terminal",label:"Start in terminal"},{id:"skill",label:"View skill"}],Ae=class extends L{constructor(){super(...arguments);this.noun="skill";this.label="";this.title="";this.header="";this.items=[];this.open=!1;this.onDocClick=e=>{this.open&&!e.composedPath().includes(this)&&this.close()}}static{this.properties={noun:{type:String},label:{type:String},title:{type:String},header:{type:String},items:{attribute:!1},open:{state:!0}}}createRenderRoot(){return this}connectedCallback(){super.connectedCallback(),document.addEventListener("mousedown",this.onDocClick)}disconnectedCallback(){document.removeEventListener("mousedown",this.onDocClick),super.disconnectedCallback()}toggle(){this.open?this.close():this.openMenu()}openMenu(){this.open=!0,this.updateComplete.then(()=>{this.placeMenu(),this.renderRoot.querySelector('[role="menuitem"]')?.focus()})}placeMenu(){let e=this.renderRoot.querySelector('[role="menu"]');if(!e)return;e.classList.remove("up");let t=e.getBoundingClientRect(),n=this.renderRoot.querySelector(".split")?.getBoundingClientRect();t.bottom>window.innerHeight&&n&&n.top>=t.height+4&&e.classList.add("up")}close(){this.open&&(this.open=!1,this.renderRoot.querySelector(".chevron")?.focus(),this.dispatchEvent(new CustomEvent("escurel-menu-closed",{bubbles:!0,composed:!0})))}select(e){this.dispatchEvent(new CustomEvent("select",{detail:e,bubbles:!0,composed:!0})),this.close()}onChevronKey(e){e.key!=="ArrowDown"||this.open||(e.preventDefault(),this.openMenu())}onMenuKey(e){let t=Array.from(this.renderRoot.querySelectorAll('[role="menuitem"]')),n=t.indexOf(e.target),s=a=>{e.preventDefault(),t[(a+t.length)%t.length]?.focus()};switch(e.key){case"Escape":return e.preventDefault(),this.close();case"ArrowDown":return s(n+1);case"ArrowUp":return s(n-1);case"Home":return s(0);case"End":return s(t.length-1);case"Tab":return this.close()}}render(){return o`<span class="split">
      <button
        class="primary"
        title=${this.title}
        @click=${()=>this.dispatchEvent(new CustomEvent("primary",{bubbles:!0,composed:!0}))}
      >
        ${this.label}
      </button>
      <button
        class="chevron"
        aria-haspopup="menu"
        aria-expanded=${this.open?"true":"false"}
        aria-label="More actions for ${this.label}"
        @click=${this.toggle}
        @keydown=${this.onChevronKey}
      >
        ▾
      </button>
      ${this.open?o`<ul role="menu" @keydown=${this.onMenuKey}>
              ${this.header?o`<li class="menu-header">${this.header}</li>`:c}
              ${this.items.map(e=>o`<li><button role="menuitem" tabindex="-1" @click=${()=>this.select(e.id)}>${e.label}</button></li>`)}
            </ul>`:c}
    </span>`}};g([w()],Ae.prototype,"noun",2),g([w()],Ae.prototype,"label",2),g([w()],Ae.prototype,"title",2),g([w()],Ae.prototype,"header",2),g([w({attribute:!1})],Ae.prototype,"items",2),g([v()],Ae.prototype,"open",2);customElements.get("escurel-split-button")||customElements.define("escurel-split-button",Ae);var pt=class extends L{constructor(){super(...arguments);this.editable=!1;this.source=!1}static{this.properties={field:{attribute:!1},editable:{type:Boolean},source:{type:Boolean}}}createRenderRoot(){return this}emit(e,t="escurel-message"){this.dispatchEvent(new CustomEvent(t,{detail:e,bubbles:!0,composed:!0}))}instanceButton(e){let{skill:t,wikilink:n,id:s}=e;return o`<escurel-split-button
      class="instance-button"
      noun="instance"
      .label=${s}
      title="Open instance"
      .header=${`skill ${t}`}
      .items=${[{id:"open",label:`Open instance \u2014 ${s}`},{id:"skill",label:`View skill \u2014 ${t}`}]}
      @primary=${()=>this.emit({type:"open-wikilink",wikilink:n})}
      @select=${a=>this.emit(a.detail==="open"?{type:"open-wikilink",wikilink:n}:{type:"view-skill",skill:t})}
    ></escurel-split-button>`}value(){let e=this.field;if(this.source&&(e.value===null||e.value===void 0||e.display===""))return o`<span class="value unavailable" title="The source did not give a value"
        >— <span class="muted">unavailable</span></span
      >`;if(e.links?.length)return o`<span class="links">${e.links.map(t=>this.instanceButton(t))}</span>`;switch(e.render){case"badge":return o`<span class="badge">${e.display}</span>`;case"markdown":return o`<div class="markdown md">${ee(e.display)}</div>`}switch(e.kind){case"bool":return this.editable?o`<input type="checkbox" aria-label=${e.label} .checked=${e.value===!0} />`:o`<span class="value">${e.value===!0?"Yes":"No"}</span>`;default:return o`<span class="value">${e.display}</span>`}}render(){let e=this.field;return o`<div
      class="field"
      data-name=${e.name}
      data-kind=${e.kind}
      data-render=${e.render}
      data-source=${this.source?"true":c}
    >
      <span class="name"
        >${e.label}${e.required?o`<span class="required" title="required"> *</span>`:c}${this.source?o`<span class="source-tag" title="A column of the source row: read-only"
                ><span class="visually-hidden"> (source column, read-only)</span></span
              >`:c}</span
      >
      <span>${this.value()}</span>
    </div>`}};g([w({attribute:!1})],pt.prototype,"field",2),g([w({type:Boolean})],pt.prototype,"editable",2),g([w({type:Boolean})],pt.prototype,"source",2);customElements.define("escurel-field",pt);var Ha=new Set(["text/markdown","text/x-markdown"]),Wa=/\.(?:md|markdown)$/i,qa=1200,ja=12;function Ua(r){return r.split(/[?#]/,1)[0]?.trim()??""}function jn(r){return r?Wa.test(Ua(r)):!1}function Kn(r){if(r.contentType){let i=r.contentType.split(";",1)[0]?.trim().toLowerCase()??"";if(Ha.has(i))return!0}return jn(r.title)||jn(r.resource)}function Un(r,i){let e=Math.min(qa,r.length,i.length);if(e===0)return 0;let t=i.charCodeAt(0);for(let n=e;n>=1;n-=1){let s=r.length-n;if(r.charCodeAt(s)!==t||!r.endsWith(i.slice(0,n)))continue;if(n>=ja)return n;let a=s===0||r[s-1]===`
`,l=n===i.length||i[n]===`
`;if(a&&l&&i.slice(0,n).trim().length>0)return n}return 0}function Ka(r){let i=r.split(`
`);for(let e=i.length-1;e>=0;e-=1){let t=i[e];if(t.trim()!=="")return t}return""}function Ga(r){let i=r.split(`
`);for(let e=0;e<i.length;e+=1){let t=i[e];if(t.trim()!=="")return t}return""}function Gn(r){let i="";for(let e of r){let t=e.text.replace(/\r\n?/g,`
`);if(t.trim()==="")continue;if(i===""){i=t;continue}let n=Un(i,t),s=i;if(n===0&&i.endsWith(`
`)){let p=i.replace(/\n+$/,""),h=Un(p,t);h>0&&(s=p,n=h)}if(n>0){i=s+t.slice(n);continue}let a=i.replace(/\n+$/,""),l=t.replace(/^\n+/,""),d=Ka(a).trimStart().startsWith("|")&&Ga(l).trimStart().startsWith("|");i=a+(d?`
`:`

`)+l}return i}var Qa=r=>/^-?\d+([.,]\d+)?$/.test(r),Ya=r=>!!r&&/^https?:\/\/\S+$/i.test(r),Kr=class extends L{constructor(){super(...arguments);this.title="";this.docView="rendered"}static{this.properties={preview:{attribute:!1},resource:{},contentType:{attribute:!1},title:{attribute:!1},docView:{state:!0}}}static{this.styles=[N,ce,B`
      :host {
        display: block;
      }
      header {
        display: flex;
        align-items: baseline;
        gap: 8px;
        flex-wrap: wrap;
        margin-bottom: 6px;
      }
      .badge {
        border: 1px solid var(--escurel-border);
        border-radius: 9px;
        padding: 0 8px;
        font-size: 0.85em;
        color: var(--escurel-muted);
      }
      .source,
      .resource {
        color: var(--escurel-muted);
        font-size: 0.9em;
      }
      .scroll {
        overflow-x: auto;
      }
      table {
        border-collapse: collapse;
        min-width: 40%;
      }
      th,
      td {
        border: 1px solid var(--escurel-border);
        padding: 3px 8px;
        text-align: left;
        white-space: nowrap;
      }
      td.num {
        text-align: right;
        font-variant-numeric: tabular-nums;
      }
      th {
        background: var(--vscode-editor-inactiveSelectionBackground, transparent);
        font-weight: 600;
      }
      /* The first column (the row's key) stays in view while the rest scrolls sideways. */
      th:first-child,
      td:first-child {
        position: sticky;
        left: 0;
        background: var(--vscode-editor-background);
        box-shadow: 1px 0 0 var(--escurel-border);
      }
      th:first-child {
        background: var(
          --vscode-editor-inactiveSelectionBackground,
          var(--vscode-editor-background)
        );
      }
      .badge .lock {
        vertical-align: -1px;
        margin-right: 3px;
      }
      dl {
        display: grid;
        grid-template-columns: minmax(120px, 200px) 1fr;
        gap: 4px 12px;
        margin: 0;
      }
      dt {
        color: var(--escurel-muted);
      }
      dd {
        margin: 0;
        white-space: pre-wrap;
        overflow-wrap: anywhere;
      }
      .doc-toolbar {
        display: flex;
        align-items: center;
        justify-content: flex-end;
        margin-bottom: 8px;
      }
      .doc-toggle {
        display: inline-flex;
        border: 1px solid var(--escurel-border);
        border-radius: 4px;
        overflow: hidden;
      }
      .doc-toggle button {
        border: 0;
        border-radius: 0;
        padding: 2px 10px;
        font-size: 0.85em;
        color: var(--escurel-muted);
        background: transparent;
      }
      .doc-toggle button + button {
        border-left: 1px solid var(--escurel-border);
      }
      .doc-toggle button[aria-pressed='true'] {
        background: var(--vscode-button-secondaryBackground, var(--vscode-editorWidget-background, #F1F5F9));
        color: var(--vscode-foreground, #0F172A);
        font-weight: 600;
      }
      .doc-rendered {
        border: 1px solid var(--escurel-border);
        border-radius: 4px;
        padding: 12px 14px;
      }
      .chunk {
        border-left: 2px solid var(--escurel-border);
        padding: 2px 10px;
        margin: 6px 0;
        white-space: pre-wrap;
      }
      .note,
      .empty {
        color: var(--escurel-muted);
        margin: 6px 0 0;
      }
      [role='alert'] {
        border: 1px solid var(--vscode-editorWarning-foreground);
        padding: 6px 10px;
      }
    `]}updated(e){super.updated(e),e.has("preview")&&(this.docView="rendered")}openOriginal(){this.dispatchEvent(new CustomEvent("open-original",{bubbles:!0,composed:!0}))}head(e){return!e&&!this.resource?c:o`<header>
      ${e?o`<span class="source">${e}</span>`:c}
      ${this.resource?Ya(this.resource)?o`<a class="resource" href=${this.resource} rel="noopener noreferrer"
                >${this.resource}</a
              >`:o`<span class="resource">${this.resource}</span>`:c}
    </header>`}render(){let e=this.preview;if(!e)return c;switch(e.kind){case"rows":return o`${this.head(e.source)}${e.columns.length===0?o`<p class="empty">The source returned no rows.</p>`:o`<div class="scroll">
                <table aria-label=${`Rows from ${e.source||"the source"}`}>
                  <thead>
                    <tr>
                      ${e.columns.map(t=>o`<th scope="col">${t}</th>`)}
                    </tr>
                  </thead>
                  <tbody>
                    ${e.rows.map(t=>o`<tr>
                          ${t.map(n=>o`<td class=${Qa(n)?"num":""}>${n}</td>`)}
                        </tr>`)}
                  </tbody>
                </table>
              </div>`}${e.truncated?o`<p class="note">Showing the first ${e.rows.length} rows; more rows exist in the source.</p>`:c}`;case"fields":return o`${this.head(e.source)}
          <dl>
            ${e.fields.map(t=>o`<dt>${t.name}</dt>
                  <dd>${t.value}</dd>`)}
          </dl>`;case"document":{let t=Kn({contentType:this.contentType||e.contentType,title:this.title||e.title,resource:this.resource});return o`${this.head("")}
          ${t?o`<div class="doc-toolbar">
                <span class="doc-toggle" role="group" aria-label="Document view">
                  <button
                    type="button"
                    aria-pressed=${this.docView==="rendered"?"true":"false"}
                    @click=${()=>this.docView="rendered"}
                  >
                    Rendered
                  </button>
                  <button
                    type="button"
                    aria-pressed=${this.docView==="chunks"?"true":"false"}
                    @click=${()=>this.docView="chunks"}
                  >
                    Chunks (${e.chunks.length})
                  </button>
                </span>
              </div>`:c}
          ${t&&this.docView==="rendered"?o`<div class="md doc-rendered">${ee(Gn(e.chunks))}</div>`:e.chunks.map(n=>o`<div class="chunk" data-anchor=${n.anchor}>${n.text}</div>`)}
          <p class="note">
            Showing ${e.chunks.length} of ${e.total} chunks.
            <button class="open-original" @click=${this.openOriginal}>Open original</button>
          </p>`}case"issue":return o`${this.head(e.source)}
          <div role="alert" title=${e.code}>The source could not be read: ${e.message}</div>`}}};customElements.get("escurel-source-preview")||customElements.define("escurel-source-preview",Kr);var Xa=[{id:"background",label:"Start in background"},{id:"plan",label:"First make a plan"},{id:"terminal",label:"Start in terminal"},{id:"skill",label:"View skill"}],Ja=[{id:"plan",label:"Review experiment plan"},{id:"skill",label:"View skill"}],Za=[{id:"background",label:"Start in background"},{id:"skill",label:"View skill"}],el=r=>r==="auto"?"Auto-updated":r==="confirm"?"Confirm first":"Approval required",tl=r=>`Autonomy of this skill: ${r}. ${r==="auto"?"An agent may change this page directly.":"An agent proposes a change and you decide before anything is applied."}`;function rl(r){let i=String(r??"").replace(/^\uFEFF/,""),e=/^---\r?\n[\s\S]*?\r?\n---(?:\r?\n|$)/.exec(i);return(e?i.slice(e[0].length):i).trim()}function Qn(r){return String(r??"").toLowerCase().replace(/[#>*_`~|-]+/g," ").replace(/\s+/g," ").trim()}function il(r,i){if(!i||i.kind!=="document")return!1;let e=rl(r);if(!e)return!0;let t=i.chunks.map(l=>l.text).join(" "),n=Qn(e),s=Qn(t);if(!n)return!0;if(!s)return!1;if(n===s||s.includes(n))return!0;let a=n.slice(0,120);return a.length>=24&&s.includes(a)&&n.length<=s.length*1.15}function nl(r,i){return((i??"").trim()||r).replace(/[_-]+/g," ").replace(/\b\w/g,t=>t.toUpperCase())}var Se=class extends L{constructor(){super(...arguments);this.hideViewToggle=!1;this.hasSideRail=!1;this.savesAreDrafts=!1;this.view="page";this.onVizRetry=()=>{this.can("refresh")&&this.send({type:"refresh"})}}static{this.styles=[N,Ft,xi,ce,B`
      :host {
        padding: 12px 20px 40px;
      }
      header {
        display: flex;
        justify-content: space-between;
        align-items: center;
        gap: 12px;
        flex-wrap: wrap;
      }
      .toggle {
        display: inline-flex;
        border: 1px solid var(--escurel-border);
        border-radius: 2px;
      }
      .toggle button[aria-pressed='true'] {
        background: var(--vscode-button-background);
        color: var(--vscode-button-foreground);
        /* Weight and an inset ring, so the selection never depends on a fill (high contrast has none). */
        font-weight: 600;
        box-shadow: inset 0 0 0 2px var(--vscode-contrastActiveBorder, transparent);
      }
      h1 {
        font-size: 1.5em;
        margin: 8px 0 2px;
      }
      .subline,
      .skill-row {
        color: var(--escurel-muted);
        font-size: 0.9em;
      }
      .skill-facts {
        color: var(--escurel-muted);
        font-size: 0.85em;
        margin-top: 2px;
      }
      .stale-badge {
        border: 1px solid var(--vscode-editorWarning-foreground);
        color: var(--vscode-editorWarning-foreground);
        border-radius: 3px;
        padding: 0 5px;
        margin-right: 6px;
        font-weight: 600;
      }
      /* A link, not a pill: high-contrast themes draw a border on every button. */
      .skill-link {
        color: var(--escurel-skill);
        font-weight: 600;
        padding: 0 2px;
        border: 0;
        text-decoration: underline;
      }
      .runs-link {
        border: 0;
        padding: 0;
        color: var(--vscode-textLink-foreground);
        text-decoration: underline;
        margin-left: 8px;
      }
      section {
        margin-top: 18px;
      }
      section > h2 {
        font-size: 1em;
        margin: 0 0 6px;
        display: flex;
        gap: 8px;
        align-items: baseline;
      }
      .gate {
        display: inline-flex;
        gap: 4px;
        align-items: center;
        padding: 1px 7px;
        border-radius: 999px;
        font-size: 0.85em;
        border: 1px solid var(--vscode-editorWarning-foreground);
        color: color-mix(
          in srgb,
          var(--vscode-editorWarning-foreground) 55%,
          var(--vscode-foreground)
        );
      }
      .gate.auto {
        border-color: var(--escurel-border);
        color: var(--escurel-muted);
      }
      .meta-bar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px 10px;
        margin: 2px 0 6px;
        color: var(--escurel-muted);
        font-size: 0.88em;
      }
      .meta-dot {
        opacity: 0.55;
      }
      .report-meta-pill strong {
        font-weight: 600;
        color: var(--escurel-muted);
        margin-right: 4px;
      }
      .source-strip .head {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
      }
      .source-strip .head .spacer {
        flex: 1;
      }
      .source-strip .notes {
        margin-top: 4px;
        color: var(--escurel-muted);
      }
      .source-strip .chip {
        display: inline-flex;
        align-items: center;
        gap: 4px;
        border: 1px solid var(--vscode-editorInfo-foreground, var(--escurel-border));
        border-radius: 9px;
        padding: 0 8px;
        white-space: nowrap;
        font-size: 0.9em;
      }
      .source-strip svg.lock {
        flex: none;
      }
      .source-strip button.retry,
      .source-strip button.add-note {
        padding: 1px 8px;
        color: var(--vscode-button-secondaryForeground);
        background: var(--vscode-button-secondaryBackground);
        border: 1px solid var(--vscode-button-border, var(--vscode-contrastBorder, transparent));
        border-radius: 2px;
        cursor: pointer;
      }
      .write-back .lead {
        display: inline-flex;
        align-items: center;
        gap: 4px;
        flex: none;
        font-weight: 700;
      }
      .write-back .lead svg {
        align-self: center;
      }
      details.page-meta {
        margin: 2px 0 6px;
        color: var(--escurel-muted);
        font-size: 0.9em;
      }
      details.page-meta summary {
        cursor: pointer;
      }
      section > h2 .lock {
        vertical-align: -1px;
        margin-right: 4px;
      }
      .source-strip {
        margin: 8px 0;
        padding: 6px 10px;
        border: 1px solid var(--escurel-border);
        border-left: 3px solid var(--vscode-textLink-foreground);
        border-radius: 3px;
        color: var(--vscode-foreground);
        background: var(--vscode-textBlockQuote-background, transparent);
      }
      .source-strip.problem {
        border-left-color: var(--vscode-editorWarning-foreground);
      }
      /* The warning colour is a ~3:1 amber on a light page: mixed with the foreground it stays amber and
         reads at 4.5:1 in every theme. The icon and the word say it as well. */
      .source-strip .issue {
        display: block;
        color: color-mix(
          in srgb,
          var(--vscode-editorWarning-foreground) 55%,
          var(--vscode-foreground)
        );
      }
      /* Data that came from an outside system: marked, and never styled as the page's own. */
      .source-strip .external {
        border: 1px solid var(--vscode-editorInfo-foreground, var(--escurel-border));
        border-radius: 3px;
        padding: 0 5px;
        white-space: nowrap;
      }
      .source-strip button.propose {
        margin-left: 8px;
        padding: 1px 8px;
        color: var(--vscode-button-secondaryForeground);
        background: var(--vscode-button-secondaryBackground);
        border: 1px solid var(--vscode-button-border, var(--vscode-contrastBorder, transparent));
        border-radius: 2px;
        cursor: pointer;
      }
      .write-back {
        display: flex;
        align-items: baseline;
        gap: 8px;
        margin: 8px 0;
        padding: 6px 10px;
        border-left: 3px solid var(--vscode-textLink-foreground);
        color: var(--vscode-foreground);
      }
      /* Inside the source box the last change is a part of it, not a banner of its own. */
      .source-strip .write-back {
        margin: 8px 0 0;
        padding: 6px 0 0;
        border-left: 0;
        border-top: 1px solid var(--escurel-border);
      }
      .write-back.problem {
        border-left-color: var(--vscode-editorWarning-foreground);
        color: color-mix(
          in srgb,
          var(--vscode-editorWarning-foreground) 55%,
          var(--vscode-foreground)
        );
      }
      /* A column of the source row: a quiet accent on its label, and the words for a screen reader. */
      .field[data-source='true'] .name {
        border-left: 2px solid var(--vscode-textLink-foreground);
        padding-left: 6px;
      }
      .visually-hidden {
        position: absolute;
        width: 1px;
        height: 1px;
        overflow: hidden;
        clip-path: inset(50%);
        white-space: nowrap;
      }
      .viewer {
        margin: 4px 0 8px;
        color: var(--escurel-muted);
      }
      .viewer button {
        appearance: none;
        background: none;
        border: 0;
        padding: 0;
        font: inherit;
        color: var(--vscode-textLink-foreground);
        text-decoration: underline;
        cursor: pointer;
      }
      .report .kpis {
        display: flex;
        flex-wrap: wrap;
        gap: 12px;
        margin: 6px 0 12px;
      }
      .report .kpi {
        min-width: 140px;
        padding: 8px 14px;
        border: 1px solid var(--vscode-widget-border, var(--vscode-panel-border));
        border-radius: 4px;
        background: var(--vscode-editorWidget-background, transparent);
      }
      .report .kpi-value {
        font-size: 1.6em;
        font-weight: 600;
        line-height: 1.2;
      }
      .report .kpi-label {
        color: var(--escurel-muted);
      }
      .report {
        container-type: inline-size;
      }
      .report table {
        border-collapse: collapse;
        margin: 6px 0;
        width: 100%;
      }
      .report .constants {
        color: var(--escurel-muted);
        margin: 2px 0 8px;
      }
      .report th,
      .report td {
        text-align: left;
        padding: 4px 10px;
        border-bottom: 1px solid var(--vscode-widget-border, var(--vscode-panel-border));
      }
      .report th {
        color: var(--escurel-muted);
        font-weight: 600;
      }
      /* On a narrow page a row would run off the edge: each row becomes a small card, a column's name
         above its value, laid out as many to a line as fit. */
      @container (max-width: 760px) {
        .report table,
        .report tbody,
        .report tr,
        .report td {
          display: block;
        }
        .report thead {
          display: none;
        }
        .report tr {
          display: grid;
          grid-template-columns: repeat(auto-fit, minmax(150px, 1fr));
          gap: 2px 12px;
          padding: 8px 4px;
          border-bottom: 1px solid var(--vscode-widget-border, var(--vscode-panel-border));
        }
        .report td {
          border: 0;
          padding: 2px 6px;
        }
        .report td::before {
          content: attr(data-label);
          display: block;
          color: var(--escurel-muted);
          font-size: 0.85em;
        }
      }
      .thread-strip {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
        margin: 8px 0;
        padding: 4px 8px;
        border: 1px solid var(--vscode-widget-border, var(--vscode-contrastBorder, transparent));
        border-radius: 3px;
        color: var(--vscode-descriptionForeground);
      }
      .thread-strip button {
        color: var(--vscode-textLink-foreground);
        text-decoration: underline;
      }
      .run-status.failed,
      .run-status.dead_letter,
      .run-status.cancelled {
        color: var(--vscode-errorForeground);
      }

      .unset-fields {
        margin-top: 8px;
        color: var(--escurel-muted);
        font-size: 0.9em;
      }
      .unset-fields summary {
        cursor: pointer;
        user-select: none;
        padding: 2px 0;
      }
      .unset-fields-list {
        margin-top: 4px;
      }
      .report-meta {
        margin-top: 8px;
      }
      .report-meta-strip {
        display: flex;
        flex-wrap: wrap;
        gap: 6px;
        align-items: center;
      }
      .report-meta-pill {
        display: inline-flex;
        align-items: center;
        gap: 4px;
        padding: 2px 9px;
        border-radius: 999px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-editorWidget-background, var(--vscode-editor-background));
        color: var(--escurel-muted);
        font-size: 0.82em;
      }
      .report-props {
        margin-top: 6px;
        color: var(--escurel-muted);
        font-size: 0.86em;
      }
      .report-props summary {
        cursor: pointer;
        user-select: none;
      }
      .report-body-section {
        margin-top: 10px;
      }
      .report-body {
        border: 0;
        padding: 0;
      }
      .summary {
        white-space: pre-wrap;
      }
      .body {
        border: 1px solid var(--escurel-border);
        border-radius: 2px;
        padding: 8px 12px;
      }
      .actions {
        display: flex;
        flex-wrap: wrap;
        gap: 8px;
      }
      .status {
        padding: 24px;
        color: var(--escurel-muted);
      }
      .error {
        color: var(--vscode-errorForeground);
      }
      .status.error {
        display: flex;
        align-items: center;
        flex-wrap: wrap;
        gap: 10px;
      }
      .status.error .viz-retry-btn {
        font: inherit;
        font-size: 0.85em;
        font-weight: 600;
        padding: 3px 10px;
        border-radius: 5px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-button-secondaryBackground);
        color: var(--vscode-button-secondaryForeground);
        cursor: pointer;
      }
    `]}static{this.properties={model:{attribute:!1},error:{attribute:!1},hostCapabilities:{attribute:!1},view:{state:!0}}}can(e){return ye(this.hostCapabilities,e)}saveNote(e){let t=e==="auto"&&!this.savesAreDrafts;return this.can("show-raw")?t?"This form is read-only. Switch to Markdown to edit. Saving applies your change directly.":"This form is read-only. Switch to Markdown to edit; a save is held as your draft until you promote it.":"This view is read-only."}connectedCallback(){super.connectedCallback(),this.addEventListener("escurel-wikilink",e=>this.onWikilink(e)),this.addEventListener("escurel-viz-retry",this.onVizRetry)}disconnectedCallback(){this.removeEventListener("escurel-viz-retry",this.onVizRetry),super.disconnectedCallback()}onWikilink(e){this.send({type:"open-wikilink",wikilink:e.detail})}send(e){this.dispatchEvent(new CustomEvent("escurel-message",{detail:e,bubbles:!0,composed:!0}))}showRaw(){this.view="markdown",this.send({type:"show-raw"})}start(e,t){if(t==="skill")return this.send({type:"view-skill",skill:e});this.send({type:"start-skill",skill:e,mode:t})}reportSection(e){let t=e.views.filter(s=>s.kind==="kpi"),n=e.views.filter(s=>s.kind==="table");return o`<section class="report">
      <h2>${e.title}</h2>
      ${t.length?o`<div class="kpis">
              ${t.map(s=>o`<div class="kpi">
                    <div class="kpi-value">${s.value}</div>
                    <div class="kpi-label">${s.label}</div>
                  </div>`)}
            </div>`:c}
      ${n.map(s=>o`${s.constants?.length?o`<p class="muted constants">
                    Same on every row: ${s.constants.map(([a,l])=>`${a} ${l}`).join(" \xB7 ")}
                  </p>`:c}
            <table>
              <thead>
                <tr>
                  ${s.columns.map(a=>o`<th scope="col">${a}</th>`)}
                </tr>
              </thead>
              <tbody>
                ${s.rows.map(a=>o`<tr>
                      ${a.map((l,d)=>o`<td data-label=${s.columns[d]??""}>${l}</td>`)}
                    </tr>`)}
              </tbody>
            </table>

            ${s.more?o`<p class="muted more">${s.more} more not shown</p>`:c}`)}
      ${e.chartsNote?o`<p class="muted charts-note">The chart for this report is not drawn in this view.</p>`:c}
    </section>`}sourceStrip(e,t){let n=Nn(e);return o`<div class="source-strip ${n.problem?"problem":""}" role="note">
      <div class="head">
        <strong>${Je()} ${n.headline}</strong>
        ${n.chips.map(s=>o`<span class="chip external" title=${s.title}>${Je()} ${s.label}</span>`)}
        <span class="spacer"></span>
        ${n.notes.action&&this.can("show-raw")?o`<button
                class="add-note"
                title="Open the Markdown tab, where your notes live"
                @click=${()=>this.showRaw()}
              >
                ${n.notes.action}
              </button>`:c}
        ${(this.can("propose-write-back")?e.writableColumns??[]:[]).map(s=>o`<button
              class="propose"
              title="Propose a change to ${s} in the source. A reviewer approves it before the source is touched."
              @click=${()=>this.send({type:"propose-write-back",field:s})}
            >
              Change ${s}…
            </button>`)}
      </div>
      <div class="notes">${n.notes.text}</div>
      ${n.issue?o`<div class="issue" title=${n.issue.detail}>
              ${n.issue.text}
              ${n.issue.retry&&this.can("refresh")?o`<button class="retry" @click=${()=>this.send({type:"refresh"})}>
                      Retry
                    </button>`:c}
            </div>`:c}
      ${t?this.writeBackLine(t):c}
    </div>`}writeBackLine(e){let t=e.outcome==="failed"||e.outcome==="rejected"||e.outcome==="conflict",n=Hn(e.outcome),s=n.tone==="ok"?Be():n.tone==="pending"?et():Ze();return o`<div class="write-back ${t?"problem":""}" role="status">
      <span class="lead">${s}<span>${n.word}</span></span
      >${Vn(e)}
    </div>`}render(){if(this.error)return o`<div class="status error" role="alert">
        <span class="error-message">${this.error}</span>
        ${this.can("refresh")?o`<button
              type="button"
              class="viz-retry-btn"
              @click=${()=>this.send({type:"refresh"})}
            >
              Retry
            </button>`:c}
      </div>`;let e=this.model;if(!e)return o`<div class="status">Loading…</div>`;let t=e.skill.autonomy;return o`
      ${this.hideViewToggle||!this.can("show-raw")?c:o`<header>
            <span class="toggle" role="group" aria-label="View">
              <button
                aria-pressed=${this.view==="page"?"true":"false"}
                @click=${()=>this.view="page"}
              >
                Page
              </button>
              <button
                aria-pressed=${this.view==="markdown"?"true":"false"}
                @click=${this.showRaw}
              >
                Markdown
              </button>
            </span>
          </header>`}
      <h1>${e.title}</h1>
      <div class="meta-bar">
        <span class="skill-inline">
          ${this.can("view-skill")?o`<button
                class="skill-link"
                title="View skill"
                @click=${()=>this.send({type:"view-skill",skill:e.skill.id})}
              >
                ${e.skill.id}
              </button>`:e.skill.id}
        </span>
        <span class="meta-dot" aria-hidden="true">·</span>
        <span class="gate ${t}" title=${tl(t)}>${el(t)}</span>
        ${e.skill.readOnly?o`<span class="chip">${e.skill.layer} · read-only</span>`:c}
        ${!this.hasSideRail&&e.lastWrittenBy?o`<span class="meta-dot" aria-hidden="true">·</span><span>Updated by ${e.lastWrittenBy}</span>`:c}
        ${!this.hasSideRail&&this.can("show-runs")?o`<button
              class="runs-link show-runs"
              title="Open Runs, showing only the runs that worked on this record"
              @click=${()=>this.send({type:"show-runs"})}
            >
              Runs
            </button>`:c}
        ${e.chat&&this.can("ask-about-record")?o`<button
              class="runs-link ask-record"
              title="Open Chat about this record: it is the context of every question"
              @click=${()=>this.send({type:"ask-about-record"})}
            >
              Ask about this record
            </button>`:c}
      </div>
      ${this.hasSideRail?c:o`<details class="page-meta">
            <summary>Page details</summary>
            <div>
              page id ${e.pageId} · data from ${Zt(e.skill.backend)}
              ${(e.skill.summary??e.skill.description)?.trim()?o` — ${(e.skill.summary??e.skill.description).trim()}`:c}
            </div>
            ${e.source&&!e.thread?o`<p class="muted no-thread-note">${Wn(!0,!1)}</p>`:c}
            ${e.skill.facts?.length?o`<div class="skill-facts">
                  ${e.skill.stale?o`<span class="stale-badge">Stale</span>`:c}
                  ${e.skill.facts.filter(n=>n!=="stale").join(" \xB7 ")}
                </div>`:c}
          </details>`}
      ${e.viewer&&this.can("view-skill")?o`<div class="viewer">
              ${e.report?"Figures from":"Chart:"}
              <button
                class="open-report"
                @click=${()=>this.send({type:"view-skill",skill:e.viewer.report})}
              >
                ${e.viewer.report}
              </button>
              ${e.report?c:"(rendered by Peacock)"}
            </div>`:c}
      ${!this.hasSideRail&&e.thread&&this.can("open-thread")&&this.can("open-run")?o`<div class="thread-strip">
              <span>Thread</span>
              <button
                class="open-thread"
                aria-label="Open thread for this page's last run"
                @click=${()=>this.send({type:"open-thread",rootEventId:e.thread.rootEventId})}
              >
                Open thread
              </button>
              <span aria-hidden="true">→</span>
              <button
                class="open-run"
                title=${e.thread.runId}
                @click=${()=>this.send({type:"open-run",runId:e.thread.runId})}
              >
                Open run
              </button>
              ${e.thread.runStatus?o`<span class="run-status ${e.thread.runStatus}"
                      >${Ie(e.thread.runStatus)}</span
                    >`:c}
              <span aria-hidden="true">→</span>
              <span>this page</span>
            </div>`:c}
      ${e.source?this.sourceStrip(e.source,e.writeBack):e.writeBack?this.writeBackLine(e.writeBack):c}

      ${(()=>{let n=u=>u.value===null||u.value===void 0||typeof u.value=="string"&&u.value.trim()===""||Array.isArray(u.value)&&u.value.length===0||!u.links?.length&&(u.display??"").trim()==="";if(!e.editable&&!!e.renderedViz?.length){let u=e.fields.filter(k=>!n(k)&&k.name!=="title"&&k.name!=="summary"),f=[],m=new Set;for(let k of u){let y=k.name.toLowerCase()==="tags",b=nl(k.name,k.label);if(Array.isArray(k.value)){let _=k.value.map(I=>String(I??"").trim()).filter(Boolean),E=0;for(let I of _)f.length<8&&(f.push({label:b,value:I,isTag:y}),E++);_.length>0&&E===_.length&&m.add(k.name)}else k.display.trim()&&f.length<8&&(f.push({label:b,value:k.display.trim()}),m.add(k.name))}let x=u.filter(k=>!m.has(k.name));return!f.length&&!x.length?c:o`<section class="report-meta">
            ${f.length?o`<div class="report-meta-strip">
                  ${f.map(k=>k.isTag?o`<span class="report-meta-pill" title=${`Tag: ${k.value}`}>#${k.value}</span>`:o`<span class="report-meta-pill"><strong>${k.label}</strong>${k.value}</span>`)}
                </div>`:c}
            ${x.length?o`<details class="report-props">
                  <summary>More properties (${x.length})</summary>
                  <div class="unset-fields-list">
                    ${x.map(k=>o`<escurel-field
                          .field=${k}
                          ?editable=${!1}
                          ?source=${ir(e.source,k)}
                        ></escurel-field>`)}
                  </div>
                </details>`:c}
          </section>`}let a=!e.editable&&!e.source,d=!e.editable?e.fields.filter(u=>u.name!=="title"&&u.name!=="name"):e.fields,p=a?d.filter(u=>u.required||!n(u)):d.filter(u=>e.editable||!n(u)||u.required),h=e.editable?[]:d.filter(u=>!u.required&&n(u));return p.length||h.length?o`<section class="fields">
              ${p.map(u=>o`<escurel-field
                    .field=${u}
                    ?editable=${e.editable}
                    ?source=${ir(e.source,u)}
                  ></escurel-field>`)}
              ${h.length?o`<details class="unset-fields">
                    <summary>
                      + ${h.length} unset optional field${h.length===1?"":"s"}
                    </summary>
                    <div class="unset-fields-list">
                      ${h.map(u=>o`<escurel-field
                            .field=${u}
                            ?editable=${e.editable}
                            ?source=${ir(e.source,u)}
                          ></escurel-field>`)}
                    </div>
                  </details>`:c}
              ${e.editable?o`<p class="muted readonly-note">Editing a field updates your live draft.</p>`:c}
            </section>`:c})()}

      ${e.report?this.reportSection(e.report):c}
      ${e.augment&&this.can("augment-action")?o`<escurel-augment
              .view=${e.augment}
              .result=${this.augmentResult}
              @augment-action=${n=>this.send({type:"augment-action",id:n.detail.id})}
              @augment-form=${n=>this.send({type:"augment-form",id:n.detail.id,values:n.detail.values})}
            ></escurel-augment>`:c}
      ${e.preview?o`<section>
              <h2>${Je()}Source data · read-only</h2>
              <escurel-source-preview
                .preview=${e.preview}
                .resource=${e.resource}
                .contentType=${e.preview.kind==="document"?e.preview.contentType:void 0}
                .title=${e.preview.kind==="document"?e.preview.title??e.title:""}
                @open-original=${()=>this.send({type:"open-original"})}
              ></escurel-source-preview>
            </section>`:c}
      ${e.summary?o`<section>
              <h2>Summary <span class="muted">agent-written</span></h2>
              <div class="summary">${e.summary}</div>
            </section>`:c}

      ${il(e.body,e.preview)?c:o`<section class=${!e.editable&&e.renderedViz?.length?"report-body-section":""}>
              ${!e.editable&&e.renderedViz?.length?c:o`<h2>${e.preview?.kind==="document"?"Notes":"Body"}</h2>`}
              <div class=${`body md ${!e.editable&&e.renderedViz?.length?"report-body":""}`}>
                ${ee(e.body,e.charts?new Map(Object.entries(e.charts)):void 0,e.renderedViz,{canRetry:this.can("refresh")})}
              </div>
            </section>`}

      ${!this.hasSideRail&&e.actions.length&&this.can("start-skill")?o`<section>
              <h2>Follow-ups <span class="muted">declared by skill ${e.skill.id}</span></h2>
              <div class="actions">
                ${e.actions.map(n=>o`<escurel-split-button
                      class="skill-button"
                      noun="skill"
                      .label=${n.label}
                      title=${n.skill==="evolve_run"?"Review the problem revision and make an experiment plan":`Starts skill ${n.skill} with an agent on this page`}
                      .header=${`skill ${n.skill}`}
                      .items=${n.skill==="evolve_run"?Ja:On(n.skill)?Za:Xa}
                      @primary=${()=>this.start(n.skill,n.skill==="evolve_run"?"plan":"background")}
                      @select=${s=>this.start(n.skill,s.detail)}
                    ></escurel-split-button>`)}
              </div>
            </section>`:c}
    `}};g([w({attribute:!1})],Se.prototype,"model",2),g([w({attribute:!1})],Se.prototype,"error",2),g([w({attribute:!1})],Se.prototype,"augmentResult",2),g([w({type:Boolean})],Se.prototype,"hideViewToggle",2),g([w({type:Boolean})],Se.prototype,"hasSideRail",2),g([w({attribute:!1})],Se.prototype,"hostCapabilities",2),g([w({type:Boolean})],Se.prototype,"savesAreDrafts",2),g([v()],Se.prototype,"view",2);customElements.define("escurel-page-as-ui",Se);var ht=class extends L{static{this.properties={model:{attribute:!1},error:{type:String},hostCapabilities:{attribute:!1}}}static{this.styles=[N,B`
      :host {
        padding: 12px 20px 40px;
      }
      .title-row {
        display: flex;
        align-items: baseline;
        gap: 12px;
        flex-wrap: wrap;
      }
      .title-row .show-markdown {
        font-size: 0.85em;
        color: var(--escurel-muted);
      }
      .nothing-yet {
        margin-top: 18px;
      }
      h1 {
        font-size: 1.5em;
        margin: 8px 0 2px;
      }
      h2 {
        font-size: 1em;
        margin: 0 0 6px;
        display: flex;
        gap: 8px;
        align-items: baseline;
      }
      section {
        margin-top: 18px;
      }
      .kind {
        color: var(--escurel-skill);
        font-weight: 600;
      }
      .lede {
        margin: 2px 0 0;
      }
      .stale-badge {
        border: 1px solid var(--vscode-editorWarning-foreground);
        color: var(--vscode-editorWarning-foreground);
        border-radius: 3px;
        padding: 0 5px;
        margin-right: 6px;
        font-weight: 600;
      }
      .provenance {
        color: var(--escurel-muted);
        font-size: 0.85em;
        margin-top: 4px;
      }
      dl.facts {
        display: grid;
        grid-template-columns: max-content 1fr;
        gap: 2px 14px;
        margin: 0;
      }
      dl.facts dt {
        color: var(--escurel-muted);
      }
      dl.facts dd {
        margin: 0;
      }
      table {
        border-collapse: collapse;
        width: 100%;
      }
      th,
      td {
        text-align: left;
        padding: 3px 12px 3px 0;
        vertical-align: top;
        border-bottom: 1px solid var(--escurel-border);
      }
      th {
        color: var(--escurel-muted);
        font-weight: 600;
      }
      ul.rows {
        list-style: none;
        padding: 0;
        margin: 0;
      }
      ul.rows li {
        display: flex;
        gap: 10px;
        align-items: baseline;
        padding: 2px 0;
      }
      .link {
        color: var(--vscode-textLink-foreground);
        text-decoration: underline;
        padding: 0;
        border: none;
      }
      .state {
        font-size: 0.85em;
        border: 1px solid var(--escurel-border);
        border-radius: 9px;
        padding: 0 6px;
      }
      .state.waiting {
        color: var(--escurel-event);
      }
      .state.done {
        color: var(--escurel-run);
      }
      .actions {
        display: flex;
        gap: 8px;
        flex-wrap: wrap;
      }
      .actions button {
        border-color: var(--escurel-skill);
      }
      details.schema-disclosure {
        margin-top: 18px;
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        padding: 8px 12px;
      }
      details.schema-disclosure > summary {
        cursor: pointer;
        font-weight: 600;
        font-size: 0.92em;
        color: var(--escurel-muted);
      }
      .status.error {
        color: var(--vscode-errorForeground);
      }
    `]}can(i){return ye(this.hostCapabilities,i)}send(i){this.dispatchEvent(new CustomEvent("escurel-message",{detail:i,bubbles:!0,composed:!0}))}render(){if(this.error)return o`<div class="status error">${this.error}</div>`;let i=this.model;if(!i)return o`<div class="status">Loading…</div>`;let e=[i.fields.length?"":"no fields declared",i.instances.items.length?"":"no records yet",i.runs.length?"":"no runs yet"].filter(Boolean);return o`
      <span class="kind">Skill</span>
      <div class="title-row">
        <h1>${i.title}</h1>
        ${this.can("show-raw")?o`<button
              class="show-markdown"
              title="Open the skill's Markdown source"
              @click=${()=>this.send({type:"show-raw"})}
            >
              Show Markdown
            </button>`:c}
      </div>
      <p class="lede">${i.summary??i.description}</p>
      ${i.facts.some(t=>t.label==="Role"&&t.value==="report")?o`<p class="muted report-note">
              This skill is a report: it draws the data of a record (for example a chart). It is
              never run, so it has no threads. Open a record that uses it to see it.
            </p>`:c}
      ${i.summary&&i.description!==i.summary?o`<p class="muted">${i.description}</p>`:c}
      ${i.provenance.length?o`<div class="provenance">
              ${i.stale?o`<span class="stale-badge">Stale</span>`:c}
              ${i.provenance.filter(t=>t!=="stale").join(" \xB7 ")}
            </div>`:c}

      ${i.instances.items.length?o`<section class="instances">
              <h2>
                Records
                <span class="muted"
                  >${i.instances.items.length}${i.instances.more?"+":""}</span
                >
              </h2>
              <ul class="rows">
                ${i.instances.items.map(t=>o`<li>
                      ${this.can("open-page")?o`<button
                            class="link"
                            @click=${()=>this.send({type:"open-page",pageId:t.pageId})}
                          >
                            ${t.title}
                          </button>`:t.title}
                    </li>`)}
              </ul>
            </section>`:c}
      ${i.actions.length||i.declaredActions?.length?o`<section class="follow-ups">
              <h2>
                Actions <span class="muted">declared by this skill</span>
              </h2>
              ${i.actions.length&&this.can("start-skill")?o`<div class="actions">
                    ${i.actions.map((t,n)=>o`<button
                          class=${n===0?"primary":""}
                          title=${`Starts skill ${t.skill}; you pick the record it works on`}
                          @click=${()=>this.send({type:"start-skill",skill:t.skill,mode:"run"})}
                        >
                          ${t.label} → ${t.skill}
                        </button>`)}
                  </div>`:c}
              ${(()=>{let t=(i.declaredActions??[]).filter(n=>!this.can("start-skill")||!i.actions.some(s=>s.label===n.label&&s.skill===n.event));return t.length?o`<ul class="rows">
                  ${t.map(n=>o`<li>
                        <span class="chip">${n.kind}</span>
                        <strong>${n.label}</strong>
                        <span class="muted">${n.event?`\u2192 ${n.event}`:n.prompt??n.name}</span>
                      </li>`)}
                </ul>`:c})()}
            </section>`:c}
      ${i.runs.length?o`<section class="runs">
              <h2>Recent runs <span class="muted">latest events for this skill</span></h2>
              <ul class="rows">
                ${i.runs.map(t=>o`<li>
                      <span class="state ${t.state}">${t.state}</span>
                      ${this.can("open-thread")?o`<button
                            class="link"
                            @click=${()=>this.send({type:"open-thread",rootEventId:t.rootEventId})}
                          >
                            ${t.title}
                          </button>`:t.title}
                      ${t.runId&&this.can("open-run")?o`<button
                              class="link open-run"
                              @click=${()=>this.send({type:"open-run",runId:t.runId})}
                            >
                              Open run
                            </button>`:c}
                      <span class="muted">${lr(t.at)}</span>
                    </li>`)}
              </ul>
            </section>`:c}
      <details class="schema-disclosure">
        <summary>
          Schema &amp; fields${i.fields.length?` (${i.fields.length})`:""}
        </summary>
        <section class="about">
          <h2>
            About ${i.readOnly?o`<span class="chip">${Je()} read-only</span>`:c}
          </h2>
          <dl class="facts">
            ${i.facts.map(t=>o`<dt title=${t.hint??c}>${t.label}</dt>
                  <dd>${t.value}</dd>`)}
          </dl>
        </section>
        ${i.fields.length?o`<section class="fields">
                <h2>Fields <span class="muted">what each ${i.id} record holds</span></h2>
                <table>
                  <thead>
                    <tr>
                      <th>Field</th>
                      <th>Needed</th>
                      <th>Holds</th>
                    </tr>
                  </thead>
                  <tbody>
                    ${i.fields.map(t=>o`<tr>
                          <td>
                            ${t.label}${t.description?o`<div class="muted">${t.description}</div>`:c}
                          </td>
                          <td>${t.required?"required":"optional"}</td>
                          <td>${t.detail}</td>
                        </tr>`)}
                  </tbody>
                </table>
              </section>`:c}
      </details>
      ${e.length?o`<p class="muted nothing-yet">${sl(e)}.</p>`:c}
    `}};g([w({attribute:!1})],ht.prototype,"model",2),g([w()],ht.prototype,"error",2),g([w({attribute:!1})],ht.prototype,"hostCapabilities",2);function sl(r){let i=r.length>1?`${r.slice(0,-1).join(", ")} and ${r.at(-1)}`:r[0]??"";return i.charAt(0).toUpperCase()+i.slice(1)}customElements.define("escurel-skill-page",ht);var pr=class extends L{static{this.styles=[N,B`
      :host {
        padding: 12px 20px 40px;
      }
      .status {
        color: var(--escurel-muted);
      }
    `]}send(i){this.dispatchEvent(new CustomEvent("escurel-message",{detail:i,bubbles:!0,composed:!0}))}render(){return this.view?o`<escurel-augment
      .view=${{...this.view,forms:[],actions:[]}}
      @augment-action=${i=>this.send({type:"augment-action",id:i.detail.id})}
    ></escurel-augment>`:o`<div class="status">Loading…</div>`}};g([w({attribute:!1})],pr.prototype,"view",2);customElements.define("escurel-review-preview",pr);var ol=1,De=class extends L{constructor(){super(...arguments);this.runtimes=[];this.selection={};this.compact=!1;this.expanded=!1;this.hideStartRunner=!1;this.datalistId=`escurel-model-presets-${ol++}`}static{this.styles=[N,B`
      :host {
        display: block;
        min-width: 0;
        width: 100%;
        box-sizing: border-box;
      }
      :host([compact]:not([expanded])) {
        display: inline-block;
        width: auto;
        max-width: 100%;
      }
      .shell {
        border: 1px solid var(--escurel-border);
        border-radius: 7px;
        background: var(--vscode-editor-background, #ffffff);
        color: var(--vscode-foreground, #0f172a);
        transition: border-color 120ms ease;
        min-width: 0;
        box-sizing: border-box;
      }
      .shell.tone-warn {
        border-color: color-mix(in srgb, var(--escurel-event, #b45309) 42%, var(--escurel-border));
        background: color-mix(in srgb, var(--escurel-event, #b45309) 4%, var(--vscode-editor-background, #ffffff));
      }
      .shell.tone-error {
        border-color: color-mix(in srgb, var(--escurel-run-failed, #b91c1c) 45%, var(--escurel-border));
        background: color-mix(in srgb, var(--escurel-run-failed, #b91c1c) 4%, var(--vscode-editor-background, #ffffff));
      }
      .summary-row {
        display: flex;
        align-items: center;
        min-height: 28px;
        gap: 4px;
        padding: 0 4px 0 0;
        min-width: 0;
      }
      .summary-btn {
        flex: 1 1 auto;
        min-width: 0;
        min-height: 28px;
        display: flex;
        align-items: center;
        gap: 6px;
        padding: 4px 6px 4px 9px;
        border: none;
        border-radius: 6px;
        background: transparent;
        color: inherit;
        text-align: left;
        font-size: 12px;
        line-height: 1.3;
        cursor: pointer;
      }
      .summary-btn:hover {
        background: color-mix(in srgb, var(--vscode-foreground, #0f172a) 4%, transparent);
      }
      .summary-text {
        flex: 1 1 auto;
        min-width: 0;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
        font-weight: 500;
      }
      .chevron {
        flex: none;
        font-size: 11px;
        color: var(--escurel-muted);
        margin-left: 2px;
      }
      .status-mark {
        flex: none;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        width: 10px;
        font-size: 10px;
        line-height: 1;
      }
      .status-mark.ok {
        color: var(--escurel-run, #047857);
      }
      .status-mark.warn {
        color: var(--escurel-event, #b45309);
      }
      .status-mark.error {
        color: var(--escurel-run-failed, #b91c1c);
      }
      .status-mark.offline {
        color: var(--escurel-muted);
      }
      .inline-start-btn {
        flex: none;
        font-size: 11.5px;
        font-weight: 600;
        padding: 2px 8px;
        border-radius: 5px;
        border: 1px solid color-mix(in srgb, var(--escurel-event, #b45309) 38%, var(--escurel-border));
        background: color-mix(in srgb, var(--escurel-event, #b45309) 10%, var(--vscode-editor-background, #ffffff));
        color: var(--escurel-event, #b45309);
        white-space: nowrap;
        cursor: pointer;
      }
      .inline-start-btn:hover {
        background: color-mix(in srgb, var(--escurel-event, #b45309) 16%, var(--vscode-editor-background, #ffffff));
      }
      .tray {
        border-top: 1px solid var(--escurel-border);
        padding: 9px 10px 8px;
        display: flex;
        flex-direction: column;
        gap: 8px;
      }
      .grid {
        display: grid;
        grid-template-columns: 60px minmax(0, 1fr);
        gap: 6px 8px;
        align-items: center;
      }
      .grid label {
        font-size: 11.5px;
        font-weight: 500;
        color: var(--escurel-muted);
        white-space: nowrap;
      }
      .grid select,
      .grid input[type='text'] {
        width: 100%;
        min-width: 0;
        box-sizing: border-box;
        font: inherit;
        font-size: 12px;
        height: 26px;
        padding: 2px 7px;
        border-radius: 5px;
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        background: var(--vscode-input-background, #ffffff);
        color: var(--vscode-input-foreground, #0f172a);
      }
      .grid select:focus-visible,
      .grid input[type='text']:focus-visible {
        outline: 1.5px solid var(--vscode-focusBorder, #0b4f4a);
        outline-offset: 0;
        border-color: var(--vscode-focusBorder, #0b4f4a);
      }
      .grid select:disabled,
      .grid input[type='text']:disabled {
        opacity: 0.65;
        background: var(--vscode-sideBar-background, #f8fafc);
        color: var(--escurel-muted);
        cursor: not-allowed;
      }
      .route-note {
        font-size: 11.5px;
        line-height: 1.35;
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
      }
      .route-note.warn {
        color: var(--escurel-event, #b45309);
      }
      .route-note.error {
        color: var(--escurel-run-failed, #b91c1c);
      }
      .route-note.offline {
        color: var(--escurel-muted);
      }
      .tray-footer {
        display: flex;
        justify-content: flex-end;
        align-items: center;
        gap: 8px;
      }
      .link-btn {
        background: none;
        border: none;
        padding: 0;
        font-size: 11.5px;
        font-weight: 500;
        color: var(--vscode-textLink-foreground, #0b4f4a);
        cursor: pointer;
        text-decoration: underline;
      }
      .link-btn:hover {
        color: var(--vscode-textLink-activeForeground, #093e3a);
      }
    `]}get evaluation(){return le(this.skill,this.selection,this.runtimes)}emitChange(e){this.selection=e;let t=le(this.skill,e,this.runtimes);this.dispatchEvent(new CustomEvent("escurel-target-change",{detail:{selection:e,evaluation:t},bubbles:!0,composed:!0}))}emitStartRunner(e){e.stopPropagation(),this.dispatchEvent(new CustomEvent("escurel-start-runner",{bubbles:!0,composed:!0}))}onRunnerChange(e){let t=e.trim()||void 0,n={...this.selection};t?n.runnerId=t:delete n.runnerId;let s=le(this.skill,n,this.runtimes);t&&n.harness&&!s.harnessChoices.some(l=>l.name===n.harness)&&delete n.harness;let a=le(this.skill,n,this.runtimes);a.modelPolicy.mode==="locked"&&n.model&&delete n.model,a.modelPolicy.mode==="select"&&n.model&&!a.modelPolicy.options.includes(n.model)&&delete n.model,n.thinking&&(!a.thinkingPolicy.supported||!a.thinkingPolicy.levels.includes(n.thinking))&&delete n.thinking,this.emitChange(n)}onHarnessChange(e){let t=e.trim()||void 0,n={...this.selection};t?n.harness=t:delete n.harness;let s=le(this.skill,n,this.runtimes);n.thinking&&(!s.thinkingPolicy.supported||!s.thinkingPolicy.levels.includes(n.thinking))&&delete n.thinking,this.emitChange(n)}onModelChange(e){let t=e.trim()||void 0,n={...this.selection};t?n.model=t:delete n.model,this.emitChange(n)}onThinkingChange(e){let t=e.trim()||void 0,n={...this.selection};t?n.thinking=t:delete n.thinking,this.emitChange(n)}onReset(){this.emitChange({})}statusGlyph(e){switch(e){case"ok":return"\u25CF";case"warn":return"\u25B2";case"error":return"!";case"offline":return"\u25CB"}}render(){let e=this.evaluation,t=e.runners.filter(b=>b.online&&b.compatible),n=e.runners.filter(b=>!b.online&&b.compatible),s=e.runners.filter(b=>!b.compatible),a=this.selection.runnerId?.trim()||"",l=!!(a&&n.some(b=>b.runnerId===a)),d=!!(a&&!e.runners.some(b=>b.runnerId===a)),p=n.filter(b=>b.runnerId!==a),h=e.harnessChoices.length>1||!!this.selection.harness||e.status==="invalid",u=this.selection.harness?.trim()||"",f=this.selection.model?.trim()||"",m=this.selection.thinking??"",x=e.resolvedRunner?.default_harness??e.harnessChoices[0]?.name,k=e.resolvedRunner?(e.resolvedRunner.harnesses??[]).find(b=>b.name===(u||e.effectiveHarness))?.default_model??void 0:void 0,y=e.resolvedRunner?.default_thinking??void 0;return o`
      <div class=${`shell tone-${e.tone}`} data-route-status=${e.status}>
        <div class="summary-row">
          <button
            type="button"
            class="summary-btn"
            aria-expanded=${this.expanded?"true":"false"}
            title=${e.detail?`${e.summary} \u2014 ${e.detail}`:e.summary}
            @click=${()=>{this.expanded=!this.expanded}}
          >
            <span class=${`status-mark ${e.tone}`} aria-hidden="true"
              >${this.statusGlyph(e.tone)}</span
            >
            <span class="summary-text">${e.summary}</span>
            <span class="chevron" aria-hidden="true">${this.expanded?"\u25BE":"\u25B8"}</span>
          </button>
          ${e.canStartRunner&&!this.hideStartRunner?o`<button
                type="button"
                class="inline-start-btn"
                data-action="start-runner"
                @click=${b=>this.emitStartRunner(b)}
              >
                Start Runner
              </button>`:c}
        </div>

        ${this.expanded?o`
              <div class="tray">
                <div class="grid">
                  <label for="rt-runner">Runner</label>
                  <select
                    id="rt-runner"
                    data-field="runner"
                    aria-label="Runner"
                    .value=${a}
                    @change=${b=>this.onRunnerChange(b.target.value)}
                  >
                    <option value="" ?selected=${a===""}>
                      ${e.eligibleRunners.length>1&&!a?`Auto (${e.eligibleRunners.length} eligible)`:"Auto"}
                    </option>
                    ${t.map(b=>{let _=[b.defaultHarness,b.defaultModel].filter(Boolean).join(" \xB7 "),E=[b.runtime.exclusive?"exclusive":"",_].filter(Boolean).join(" \xB7 ");return o`<option
                        value=${b.runnerId}
                        ?selected=${a===b.runnerId}
                      >
                        ${b.displayName}${E?` (${E})`:""}
                      </option>`})}
                    ${l?(()=>{let b=n.find(_=>_.runnerId===a);return o`<option value=${b.runnerId} ?selected=${!0}>
                            ${b.displayName} (offline${b.offlineAge?`, ${b.offlineAge}`:""})
                          </option>`})():c}
                    ${d?o`<option value=${a} ?selected=${!0}>
                          ${a} (offline)
                        </option>`:c}
                    ${p.length?o`<optgroup label="Offline">
                          ${p.map(b=>o`<option value=${b.runnerId} disabled>
                              ${b.displayName} (offline${b.offlineAge?`, ${b.offlineAge}`:""})
                            </option>`)}
                        </optgroup>`:c}
                    ${s.length?o`<optgroup label="Incompatible">
                          ${s.map(b=>o`<option
                              value=${b.runnerId}
                              ?disabled=${a!==b.runnerId}
                              ?selected=${a===b.runnerId}
                            >
                              ${b.displayName}${b.incompatibleReason?` \u2014 ${b.incompatibleReason}`:""}
                            </option>`)}
                        </optgroup>`:c}
                  </select>

                  ${h?o`
                        <label for="rt-harness">Harness</label>
                        <select
                          id="rt-harness"
                          data-field="harness"
                          aria-label="Harness"
                          .value=${u}
                          @change=${b=>this.onHarnessChange(b.target.value)}
                        >
                          <option value="" ?selected=${u===""}>
                            ${x?`${x} (default)`:"Default"}
                          </option>
                          ${u&&!e.harnessChoices.some(b=>b.name===u)?o`<option value=${u} ?selected=${!0}>
                                ${u}
                              </option>`:c}
                          ${e.harnessChoices.map(b=>o`<option
                              value=${b.name}
                              ?selected=${u===b.name}
                            >
                              ${b.name}
                            </option>`)}
                        </select>
                      `:c}

                  <label for="rt-model">Model</label>
                  ${e.modelPolicy.mode==="locked"?o`<input
                        id="rt-model"
                        type="text"
                        data-field="model"
                        aria-label="Model"
                        disabled
                        value=""
                        placeholder="Locked by runner"
                      />`:e.modelPolicy.mode==="select"?o`<select
                          id="rt-model"
                          data-field="model"
                          aria-label="Model"
                          .value=${f}
                          @change=${b=>this.onModelChange(b.target.value)}
                        >
                          <option value="" ?selected=${f===""}>
                            ${k?`${k} (default)`:"Default"}
                          </option>
                          ${f&&!e.modelPolicy.options.includes(f)?o`<option value=${f} ?selected=${!0}>
                                ${f}
                              </option>`:c}
                          ${e.modelPolicy.options.map(b=>o`<option value=${b} ?selected=${f===b}>
                              ${b}
                            </option>`)}
                        </select>`:o`
                          <input
                            id="rt-model"
                            type="text"
                            data-field="model"
                            aria-label="Model"
                            list=${this.datalistId}
                            placeholder=${k||"Harness default"}
                            .value=${f}
                            @input=${b=>this.onModelChange(b.target.value)}
                          />
                          ${e.modelPolicy.options.length?o`<datalist id=${this.datalistId}>
                                ${e.modelPolicy.options.map(b=>o`<option value=${b}></option>`)}
                              </datalist>`:c}
                        `}

                  <label for="rt-thinking">Thinking</label>
                  <select
                    id="rt-thinking"
                    data-field="thinking"
                    aria-label="Thinking"
                    ?disabled=${!e.thinkingPolicy.supported}
                    .value=${e.thinkingPolicy.supported?m:""}
                    @change=${b=>this.onThinkingChange(b.target.value)}
                  >
                    ${e.thinkingPolicy.supported?o`
                          <option value="" ?selected=${m===""}>
                            ${y?`${Tr(y)} (default)`:"Default"}
                          </option>
                          ${e.thinkingPolicy.levels.map(b=>o`<option
                              value=${b}
                              ?selected=${m===b}
                            >
                              ${Tr(b)}
                            </option>`)}
                        `:o`<option value="">Not supported</option>`}
                  </select>
                </div>

                ${e.detail&&e.tone!=="ok"?o`<div class=${`route-note ${e.tone}`} role="status">
                      <span>${e.detail}</span>
                      ${e.status==="pinned_offline"?o`<button
                            type="button"
                            class="link-btn"
                            data-action="use-auto"
                            @click=${()=>this.onRunnerChange("")}
                          >
                            Use Auto
                          </button>`:c}
                    </div>`:c}

                ${e.hasOverrides?o`<div class="tray-footer">
                      <button
                        type="button"
                        class="link-btn"
                        data-action="reset-target"
                        @click=${()=>this.onReset()}
                      >
                        Reset
                      </button>
                    </div>`:c}
              </div>
            `:c}
      </div>
    `}};g([w({attribute:!1})],De.prototype,"skill",2),g([w({attribute:!1})],De.prototype,"runtimes",2),g([w({attribute:!1})],De.prototype,"selection",2),g([w({type:Boolean,reflect:!0})],De.prototype,"compact",2),g([w({type:Boolean,reflect:!0})],De.prototype,"expanded",2),g([w({type:Boolean,attribute:"hide-start-runner",reflect:!0})],De.prototype,"hideStartRunner",2);customElements.get("escurel-run-target")||customElements.define("escurel-run-target",De);function al(r){if(!r)return"";let i=ne(r);if(!i)return"";let e=Math.max(0,Math.floor((Date.now()-i.getTime())/6e4));if(e<1)return"now";if(e<60)return`${e}m`;let t=Math.floor(e/60);return t<24?`${t}h`:`${Math.floor(t/24)}d`}function ll(r){let i=(r.rawStatus??r.status).toLowerCase();return i==="processed"||i==="done"?{label:"Done",tone:"ok"}:i==="planned"||i==="plan ready"?{label:"Plan",tone:"accent"}:i==="running"?{label:"Running",tone:"accent"}:i==="failed"||i==="dead_letter"||i==="gave up"||i==="cancelled"?{label:i==="cancelled"?"Cancelled":"Failed",tone:"bad"}:{label:r.status,tone:"warn"}}var Y=class extends L{constructor(){super(...arguments);this.viewKind="home";this.pageId="";this.skillId="";this.skills=[];this.runtimes=[];this.followUpActions=[];this.recentRuns=[];this.links=[];this.aboutRows=[];this.technicalRows=[];this.canShowRuns=!1;this.canOpenRun=!1;this.compactMobile=!1;this.selectedSkill="";this.selectedMode="run";this.targetSelection={};this.noteOpen=!1;this.noteText="";this.submitting=!1;this.errorMessage=""}static{this.styles=[N,B`
      :host {
        display: flex;
        flex-direction: column;
        min-width: 0;
        color: var(--vscode-foreground, #0f172a);
        background: var(--vscode-sideBar-background, #f8fafc);
        font-size: 12.5px;
      }
      .rail-header {
        display: flex;
        align-items: center;
        justify-content: space-between;
        height: 38px;
        padding: 0 10px 0 14px;
        border-bottom: 1px solid var(--escurel-border);
        box-sizing: border-box;
        flex: none;
      }
      .section-title {
        font-size: 11px;
        font-weight: 600;
        text-transform: uppercase;
        letter-spacing: 0.05em;
        color: var(--escurel-muted);
        margin: 0;
      }
      .close-btn {
        width: 24px;
        height: 24px;
        padding: 0;
        border: none;
        border-radius: 5px;
        background: transparent;
        color: var(--escurel-muted);
        font-size: 15px;
        line-height: 1;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        cursor: pointer;
      }
      .close-btn:hover {
        background: var(--vscode-list-hoverBackground, #e2e8f0);
        color: var(--vscode-foreground, #0f172a);
      }
      .rail-section {
        padding: 12px 14px;
        border-bottom: 1px solid var(--escurel-border);
        display: flex;
        flex-direction: column;
        gap: 9px;
      }
      .rail-section:last-child {
        border-bottom: none;
      }
      .section-head {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 6px;
      }
      .run-grid {
        display: grid;
        grid-template-columns: 44px minmax(0, 1fr);
        gap: 7px 8px;
        align-items: center;
      }
      .run-grid label {
        font-size: 12px;
        font-weight: 500;
        color: var(--escurel-muted);
        white-space: nowrap;
      }
      .run-grid select {
        width: 100%;
        min-width: 0;
        height: 28px;
        padding: 2px 7px;
        font: inherit;
        font-size: 12px;
        border-radius: 6px;
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        background: var(--vscode-input-background, #ffffff);
        color: var(--vscode-input-foreground, #0f172a);
        box-sizing: border-box;
      }
      .run-grid select:focus-visible,
      .note-input:focus-visible {
        outline: 2px solid color-mix(in srgb, var(--vscode-focusBorder, #0b4f4a) 35%, transparent);
        outline-offset: 0;
        border-color: var(--vscode-focusBorder, #0b4f4a);
      }
      .segmented {
        display: grid;
        grid-template-columns: 1fr 1fr;
        padding: 2px;
        border-radius: 7px;
        background: color-mix(in srgb, var(--vscode-foreground, #0f172a) 5%, transparent);
        border: 1px solid var(--escurel-border);
        box-sizing: border-box;
      }
      .segmented button {
        border: 1px solid transparent;
        background: transparent;
        color: var(--escurel-muted);
        font-size: 12px;
        font-weight: 500;
        padding: 3px 8px;
        border-radius: 5px;
        cursor: pointer;
      }
      .segmented button[aria-pressed='true'] {
        background: var(--vscode-editor-background, #ffffff);
        border-color: var(--escurel-border);
        color: var(--vscode-foreground, #0f172a);
        font-weight: 600;
        box-shadow: 0 1px 2px color-mix(in srgb, #0f172a 7%, transparent);
      }
      .note-toggle {
        align-self: flex-start;
        background: none;
        border: none;
        padding: 0;
        font-size: 12px;
        color: var(--escurel-muted);
        cursor: pointer;
      }
      .note-toggle:hover {
        color: var(--vscode-foreground, #0f172a);
      }
      .note-input {
        width: 100%;
        min-height: 58px;
        box-sizing: border-box;
        font: inherit;
        font-size: 12px;
        padding: 6px 8px;
        border-radius: 6px;
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        background: var(--vscode-input-background, #ffffff);
        color: var(--vscode-input-foreground, #0f172a);
        resize: vertical;
      }
      .run-cta {
        width: 100%;
        height: 30px;
        border-radius: 7px;
        font-size: 12.5px;
        font-weight: 600;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        gap: 6px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-button-secondaryBackground, #f1f5f9);
        color: var(--vscode-button-secondaryForeground, #0f172a);
        cursor: pointer;
      }
      .run-cta.primary {
        background: var(--vscode-button-background, #0b4f4a);
        color: var(--vscode-button-foreground, #ffffff);
        border-color: transparent;
      }
      .run-cta.primary:hover:not(:disabled) {
        background: var(--vscode-button-hoverBackground, #093e3a);
      }
      .run-cta:disabled {
        opacity: 0.5;
        cursor: not-allowed;
      }
      .rail-banner {
        font-size: 11.5px;
        padding: 6px 8px;
        border-radius: 6px;
        border: 1px solid var(--escurel-border);
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 6px;
      }
      .rail-banner.ok {
        color: var(--escurel-run, #047857);
        background: color-mix(in srgb, currentColor 8%, transparent);
        border-color: color-mix(in srgb, currentColor 28%, transparent);
      }
      .rail-banner.error {
        color: var(--escurel-run-failed, #b91c1c);
        background: color-mix(in srgb, currentColor 8%, transparent);
        border-color: color-mix(in srgb, currentColor 28%, transparent);
      }
      .link-btn {
        background: none;
        border: none;
        padding: 0;
        font-size: 11.5px;
        font-weight: 500;
        color: var(--vscode-textLink-foreground, #0b4f4a);
        cursor: pointer;
        text-decoration: underline;
      }
      .flat-list {
        list-style: none;
        margin: 0;
        padding: 0;
        display: flex;
        flex-direction: column;
        gap: 2px;
      }
      .run-row {
        width: 100%;
        display: flex;
        align-items: center;
        gap: 6px;
        padding: 4px 6px;
        margin: 0 -6px;
        width: calc(100% + 12px);
        border: none;
        border-radius: 6px;
        background: transparent;
        color: inherit;
        text-align: left;
        font-size: 12px;
        cursor: pointer;
        box-sizing: border-box;
      }
      .run-row:hover {
        background: var(--vscode-list-hoverBackground, #e2e8f0);
      }
      .run-dot {
        flex: none;
        font-size: 9px;
      }
      .run-dot.ok {
        color: var(--escurel-run, #047857);
      }
      .run-dot.accent {
        color: var(--vscode-textLink-foreground, #0b4f4a);
      }
      .run-dot.warn {
        color: var(--escurel-event, #b45309);
      }
      .run-dot.bad {
        color: var(--escurel-run-failed, #b91c1c);
      }
      .run-status {
        font-weight: 500;
        white-space: nowrap;
      }
      .run-harness {
        flex: 1 1 auto;
        min-width: 0;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
        color: var(--escurel-muted);
      }
      .run-age {
        flex: none;
        color: var(--escurel-muted);
        font-variant-numeric: tabular-nums;
        font-size: 11.5px;
      }
      .run-arrow {
        flex: none;
        color: var(--escurel-muted);
      }
      .edge-link {
        width: calc(100% + 12px);
        margin: 0 -6px;
        padding: 4px 6px;
        border: none;
        border-radius: 6px;
        background: transparent;
        color: inherit;
        text-align: left;
        display: flex;
        align-items: center;
        gap: 6px;
        font-size: 12px;
        cursor: pointer;
        box-sizing: border-box;
      }
      .edge-link:hover {
        background: var(--vscode-list-hoverBackground, #e2e8f0);
      }
      .edge-dir {
        flex: none;
        color: var(--escurel-muted);
      }
      .edge-title {
        flex: 1 1 auto;
        min-width: 0;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }
      .about-dl {
        display: grid;
        grid-template-columns: max-content minmax(0, 1fr);
        gap: 4px 12px;
        margin: 0;
        font-size: 12px;
      }
      .about-dl dt {
        color: var(--escurel-muted);
      }
      .about-dl dd {
        margin: 0;
        min-width: 0;
        overflow-wrap: anywhere;
      }
      details.tech-meta {
        margin-top: 2px;
        font-size: 11.5px;
        color: var(--escurel-muted);
      }
      details.tech-meta > summary {
        cursor: pointer;
        user-select: none;
      }
      details.tech-meta .about-dl {
        margin-top: 6px;
        font-size: 11px;
        font-family: var(--vscode-editor-font-family, ui-monospace, monospace);
      }
    `]}willUpdate(e){(e.has("pageId")||e.has("skillId")||e.has("viewKind"))&&(this.selectedSkill=this.skillId||this.userSkills[0]?.id||"",this.selectedMode=this.selectedSkill==="evolve_run"?"plan":"run",this.errorMessage="",this.confirmation=void 0,this.noteOpen=!1,this.noteText="")}get userSkills(){return this.skills.filter(e=>!Me(e.id))}get activeSkillObj(){return this.skills.find(e=>e.id===this.selectedSkill)}prefillSkill(e,t="run"){this.selectedSkill=e.trim()||this.skillId,this.selectedMode=t,this.errorMessage="",this.confirmation=void 0,this.updateComplete.then(()=>{let n=this.renderRoot.querySelector('button[data-action="rail-run"]');(this.renderRoot.querySelector('select[data-field="skill"]')??n)?.focus()})}async submit(){if(!this.transport?.captureEvent){this.errorMessage="This transport does not support triggering runs.";return}let e=this.selectedSkill.trim();if(!e){this.errorMessage="Choose a skill to run.";return}let t=le(this.activeSkillObj,this.targetSelection,this.runtimes);if(t.ctaMode==="disabled"){this.errorMessage=t.detail||t.summary;return}this.submitting=!0,this.errorMessage="",this.confirmation=void 0;try{let n=at({skill:e,...this.viewKind==="page"&&this.pageId?{pageId:this.pageId}:{},mode:this.selectedMode,...this.targetSelection.harness?{harness:this.targetSelection.harness}:{},...this.targetSelection.model?{model:this.targetSelection.model}:{},...this.targetSelection.thinking?{thinking:this.targetSelection.thinking}:{},...this.targetSelection.runnerId?{runnerId:this.targetSelection.runnerId}:{},...t.pinnedRunnerLabel?{runnerLabel:t.pinnedRunnerLabel}:{},...this.noteText.trim()?{body:this.noteText.trim()}:{}}),s=await this.transport.captureEvent(n);this.confirmation={eventId:s.event_id,...s.run_id?{runId:s.run_id}:{}},this.noteText="",this.noteOpen=!1,this.dispatchEvent(new CustomEvent("escurel-rail-triggered",{detail:{eventId:s.event_id,...s.run_id?{runId:s.run_id}:{},skill:e,mode:this.selectedMode},bubbles:!0,composed:!0}))}catch(n){this.errorMessage=n instanceof Error?n.message:String(n)}finally{this.submitting=!1}}renderRunSection(){if(this.viewKind!=="page"&&this.viewKind!=="skill")return c;let e=le(this.activeSkillObj,this.targetSelection,this.runtimes),t=this.followUpActions,n=this.userSkills,s=t.some(l=>l.skill===this.selectedSkill)||n.some(l=>l.id===this.selectedSkill),a=this.submitting?o`<span class="escurel-spinner" aria-hidden="true"></span>Queuing…`:e.ctaMode==="queue"?this.selectedMode==="plan"?"Queue Plan":"Queue":this.selectedMode==="plan"?"Make Plan":"Run";return o`
      <section class="rail-section" aria-label="Run skill">
        <div class="run-grid">
          <label for="rail-skill">Skill</label>
          <select
            id="rail-skill"
            data-field="skill"
            aria-label="Skill"
            .value=${this.selectedSkill}
            @change=${l=>{let d=l.target.value;this.selectedSkill=d,d==="evolve_run"&&(this.selectedMode="plan")}}
          >
            ${!s&&this.selectedSkill?o`<option value=${this.selectedSkill} ?selected=${!0}>
                  ${this.selectedSkill}
                </option>`:c}
            ${t.length?o`<optgroup label="Follow-ups">
                  ${t.map(l=>o`<option
                      value=${l.skill}
                      ?selected=${l.skill===this.selectedSkill}
                    >
                      ${l.label}
                    </option>`)}
                </optgroup>`:c}
            ${t.length?o`<optgroup label="Skills">
                  ${n.map(l=>o`<option value=${l.id} ?selected=${l.id===this.selectedSkill}>
                      ${l.title??l.id}
                    </option>`)}
                </optgroup>`:n.map(l=>o`<option value=${l.id} ?selected=${l.id===this.selectedSkill}>
                    ${l.title??l.id}
                  </option>`)}
          </select>

          <label>Mode</label>
          <div class="segmented" role="group" aria-label="Run mode">
            <button
              type="button"
              data-mode="run"
              aria-pressed=${this.selectedMode==="run"?"true":"false"}
              @click=${()=>{this.selectedMode="run"}}
            >
              Run
            </button>
            <button
              type="button"
              data-mode="plan"
              aria-pressed=${this.selectedMode==="plan"?"true":"false"}
              @click=${()=>{this.selectedMode="plan"}}
            >
              Plan
            </button>
          </div>
        </div>

        <escurel-run-target
          .skill=${this.activeSkillObj}
          .runtimes=${this.runtimes}
          .selection=${this.targetSelection}
          .hideStartRunner=${this.compactMobile}
          @escurel-target-change=${l=>{this.targetSelection=l.detail.selection}}
        ></escurel-run-target>

        ${this.noteOpen?o`<textarea
              class="note-input"
              data-field="note"
              aria-label="Run instructions or note"
              placeholder="Add instructions or context…"
              .value=${this.noteText}
              @input=${l=>{this.noteText=l.target.value}}
            ></textarea>`:o`<button
              type="button"
              class="note-toggle"
              data-action="toggle-note"
              @click=${()=>{this.noteOpen=!0}}
            >
              + Add note…
            </button>`}

        <button
          type="button"
          class=${`run-cta${e.ctaMode==="queue"?"":" primary"}`}
          data-action="rail-run"
          ?disabled=${this.submitting||!this.selectedSkill||e.ctaMode==="disabled"}
          @click=${()=>void this.submit()}
        >
          ${a}
        </button>

        ${this.errorMessage?o`<div class="rail-banner error" role="alert">${this.errorMessage}</div>`:c}

        ${this.confirmation?o`<div class="rail-banner ok" role="status">
              <span>Queued</span>
              <button
                type="button"
                class="link-btn"
                data-action="open-queued-run"
                @click=${()=>this.dispatchEvent(new CustomEvent("escurel-open-run",{detail:{eventId:this.confirmation.eventId,...this.confirmation.runId?{runId:this.confirmation.runId}:{},skill:this.selectedSkill,...this.pageId?{pageId:this.pageId}:{}},bubbles:!0,composed:!0}))}
              >
                Open run →
              </button>
            </div>`:c}
      </section>
    `}renderRecentRunsSection(){if(!this.recentRuns.length)return c;let e=this.recentRuns.slice(0,5);return o`
      <section class="rail-section" aria-label="Recent runs">
        <div class="section-head">
          <h3 class="section-title">RECENT RUNS</h3>
          ${this.canShowRuns&&this.pageId?o`<button
                type="button"
                class="link-btn"
                data-action="show-all-runs"
                @click=${()=>this.dispatchEvent(new CustomEvent("escurel-rail-show-runs",{detail:{pageId:this.pageId},bubbles:!0,composed:!0}))}
              >
                All →
              </button>`:c}
        </div>
        <ul class="flat-list">
          ${e.map(t=>{let n=ll(t),s=al(t.at);return o`<li>
              <button
                type="button"
                class="run-row"
                data-run-id=${t.runId}
                title=${`${t.title} (${t.runId})`}
                @click=${()=>this.dispatchEvent(new CustomEvent("escurel-rail-open-run",{detail:{runId:t.runId},bubbles:!0,composed:!0}))}
              >
                <span class=${`run-dot ${n.tone}`} aria-hidden="true">●</span>
                <span class="run-status">${n.label}</span>
                <span class="run-harness">${t.harness??t.shortId}</span>
                ${s?o`<span class="run-age">${s}</span>`:c}
                <span class="run-arrow" aria-hidden="true">→</span>
              </button>
            </li>`})}
        </ul>
      </section>
    `}renderLinksSection(){return this.links.length?o`
      <section class="rail-section" aria-label="Links">
        <h3 class="section-title">LINKS</h3>
        <ul class="flat-list">
          ${this.links.map(e=>o`<li>
              <button
                type="button"
                class="edge-link"
                title=${e.edge.page_id}
                @click=${()=>this.dispatchEvent(new CustomEvent("escurel-rail-open-edge",{detail:{edge:e.edge},bubbles:!0,composed:!0}))}
              >
                <span class="edge-dir" aria-hidden="true"
                  >${e.direction==="inbound"?"\u2190":"\u2192"}</span
                >
                <span class="edge-title">${e.title}</span>
              </button>
            </li>`)}
        </ul>
      </section>
    `:c}renderAboutSection(){return!this.aboutRows.length&&!this.technicalRows.length?c:o`
      <section class="rail-section" aria-label="About">
        <div class="section-head">
          <h3 class="section-title">ABOUT</h3>
          ${!this.recentRuns.length&&this.canShowRuns&&this.pageId?o`<button
                type="button"
                class="link-btn"
                data-action="show-all-runs"
                @click=${()=>this.dispatchEvent(new CustomEvent("escurel-rail-show-runs",{detail:{pageId:this.pageId},bubbles:!0,composed:!0}))}
              >
                Runs →
              </button>`:c}
        </div>
        ${this.aboutRows.length?o`<dl class="about-dl">
              ${this.aboutRows.map(e=>o`<dt>${e.label}</dt><dd>${e.value}</dd>`)}
            </dl>`:c}
        ${this.technicalRows.length?o`<details class="tech-meta">
              <summary>Technical</summary>
              <dl class="about-dl">
                ${this.technicalRows.map(e=>o`<dt>${e.label}</dt><dd>${e.value}</dd>`)}
              </dl>
            </details>`:c}
      </section>
    `}render(){let e=this.viewKind==="page"||this.viewKind==="skill";return o`
      <div class="rail-header">
        <span class="section-title">${e?"RUN":"INFO"}</span>
        <button
          type="button"
          class="close-btn"
          data-action="close-context"
          aria-label="Close rail"
          title="Close rail"
          @click=${()=>this.dispatchEvent(new CustomEvent("escurel-rail-close",{bubbles:!0,composed:!0}))}
        >
          ×
        </button>
      </div>
      ${this.renderRunSection()}
      ${this.renderRecentRunsSection()}
      ${this.renderLinksSection()}
      ${this.renderAboutSection()}
    `}};g([w({attribute:!1})],Y.prototype,"transport",2),g([w({type:String})],Y.prototype,"viewKind",2),g([w({type:String})],Y.prototype,"pageId",2),g([w({type:String})],Y.prototype,"skillId",2),g([w({attribute:!1})],Y.prototype,"skills",2),g([w({attribute:!1})],Y.prototype,"runtimes",2),g([w({attribute:!1})],Y.prototype,"followUpActions",2),g([w({attribute:!1})],Y.prototype,"recentRuns",2),g([w({attribute:!1})],Y.prototype,"links",2),g([w({attribute:!1})],Y.prototype,"aboutRows",2),g([w({attribute:!1})],Y.prototype,"technicalRows",2),g([w({type:Boolean})],Y.prototype,"canShowRuns",2),g([w({type:Boolean})],Y.prototype,"canOpenRun",2),g([w({type:Boolean,attribute:"compact-mobile",reflect:!0})],Y.prototype,"compactMobile",2),g([v()],Y.prototype,"selectedSkill",2),g([v()],Y.prototype,"selectedMode",2),g([v()],Y.prototype,"targetSelection",2),g([v()],Y.prototype,"noteOpen",2),g([v()],Y.prototype,"noteText",2),g([v()],Y.prototype,"submitting",2),g([v()],Y.prototype,"errorMessage",2),g([v()],Y.prototype,"confirmation",2);customElements.get("escurel-run-rail")||customElements.define("escurel-run-rail",Y);var dl=/^[A-Za-z0-9_-]+$/;function Gr(r){return JSON.stringify(r)}function cl(r){let i=r.trim();if(i.length>=2&&i.startsWith('"')&&i.endsWith('"'))try{let e=JSON.parse(i);if(typeof e=="string")return e}catch{return i.slice(1,-1).replace(/\\"/g,'"').replace(/\\\\/g,"\\")}return i.length>=2&&i.startsWith("'")&&i.endsWith("'")?i.slice(1,-1).replace(/''/g,"'"):i}function Yn(r){let i=String(r??"").replace(/^\uFEFF/,""),e=/^---\r?\n([\s\S]*?)\r?\n---(?:\r?\n|$)/.exec(i);if(!e)return[];let t=(e[1]??"").split(/\r?\n/),n=[];for(let s=0;s<t.length;s++){let a=t[s]??"";if(!a.trim()||/^\s/.test(a)||a.trimStart().startsWith("#"))continue;let l=/^([A-Za-z0-9_-]+):[ \t]*(.*)$/.exec(a);if(!l)continue;let d=l[1]??"",p=(l[2]??"").trim();!d||Rt.has(d)||p===""&&s+1<t.length&&/^[ \t]+\S/.test(t[s+1]??"")||/^[|>][+-]?\d*$/.test(p)||/^[\[{]/.test(p)||n.push({key:d,value:cl(p)})}return n}function Xn(r,i){let e=Object.entries(i).filter(([k])=>dl.test(k)&&!Rt.has(k));if(e.length===0)return r;let t=String(r??""),n=t.startsWith("\uFEFF"),s=n?t.slice(1):t,a=/^(---\r?\n)([\s\S]*?)(\r?\n---(?:\r?\n|$))/.exec(s);if(!a){let k=s.includes(`\r
`)?`\r
`:`
`,y=e.map(([_,E])=>`${_}: ${Gr(E)}`),b=`---${k}${y.join(k)}${k}---${k}`;return`${n?"\uFEFF":""}${b}${s}`}let l=a[1],d=a[2],p=a[3],h=s.slice(a[0].length),u=l.includes(`\r
`)?`\r
`:`
`,f=new Map(e),m=d.split(/\r?\n/),x=[];for(let k=0;k<m.length;k++){let y=m[k];if(!y.trim()||/^\s/.test(y)||y.trimStart().startsWith("#")){x.push(y);continue}let b=/^([A-Za-z0-9_-]+):[ \t]*(.*)$/.exec(y);if(!b){x.push(y);continue}let _=b[1],E=(b[2]??"").trim();if(!f.has(_)){x.push(y);continue}if(E===""&&k+1<m.length&&/^[ \t]+\S/.test(m[k+1]??"")||/^[|>][+-]?\d*$/.test(E)||/^[\[{]/.test(E)){f.delete(_),x.push(y);continue}x.push(`${_}: ${Gr(f.get(_))}`),f.delete(_)}for(let[k,y]of f)x.push(`${k}: ${Gr(y)}`);return`${n?"\uFEFF":""}${l}${x.join(u)}${p}${h}`}function ul(r){let i=0;for(let e of r)e&&(i+=e.split(/\r?\n/).length);return i}var pe=class extends L{constructor(){super(...arguments);this.diffError="";this.busy=!1;this.compactMobile=!1;this.editOpen=!1;this.fieldOrder=[];this.originalFields={};this.fieldDrafts={};this.activeTab="changes";this.confirmingDiscard=!1;this.lastDraftKey="";this.cachedEditedKey=""}static{this.styles=[N,ce,B`
      :host {
        display: block;
        color: var(--vscode-foreground, #0f172a);
        font-family: var(--vscode-font-family);
      }

      .card {
        display: flex;
        flex-direction: column;
        gap: 12px;
      }

      .hero {
        padding: 15px 16px;
        border: 1px solid var(--escurel-border);
        border-left: 4px solid var(--vscode-focusBorder, #0b5d56);
        border-radius: 10px;
        background: var(--vscode-sideBar-background, #f8fafc);
        display: flex;
        flex-direction: column;
        gap: 10px;
      }

      .hero.is-conflict {
        border-left-color: #b45309;
      }

      .hero.is-create {
        border-left-color: #15803d;
      }

      .hero-top {
        display: flex;
        align-items: flex-start;
        justify-content: space-between;
        gap: 12px;
        flex-wrap: wrap;
      }

      .hero-main {
        flex: 1 1 240px;
        min-width: 0;
        display: flex;
        flex-direction: column;
        gap: 4px;
      }

      .verdict-row {
        display: flex;
        align-items: center;
        flex-wrap: wrap;
        gap: 8px;
        font-size: 0.84em;
      }

      .verdict-pill {
        display: inline-flex;
        align-items: center;
        font-size: 0.78em;
        font-weight: 700;
        text-transform: uppercase;
        letter-spacing: 0.04em;
        padding: 2px 8px;
        border-radius: 999px;
        background: color-mix(in srgb, var(--vscode-textLink-foreground, #0b4f4a) 14%, transparent);
        color: var(--vscode-textLink-foreground, #0b4f4a);
        border: 1px solid color-mix(in srgb, var(--vscode-textLink-foreground, #0b4f4a) 38%, transparent);
      }

      .verdict-pill.is-create {
        background: color-mix(in srgb, var(--vscode-charts-green, #166534) 16%, transparent);
        color: var(--vscode-charts-green, #166534);
        border-color: color-mix(in srgb, var(--vscode-charts-green, #166534) 40%, transparent);
      }

      .verdict-pill.is-conflict {
        background: color-mix(in srgb, var(--vscode-editorWarning-foreground, #b45309) 16%, transparent);
        color: var(--vscode-editorWarning-foreground, #92400e);
        border-color: color-mix(in srgb, var(--vscode-editorWarning-foreground, #b45309) 42%, transparent);
      }

      .headline {
        margin: 0;
        font-size: 1.22em;
        line-height: 1.28;
        font-weight: 700;
        overflow-wrap: anywhere;
      }

      .impact {
        margin: 0;
        font-size: 0.93em;
      }

      .reason-callout {
        padding: 8px 11px;
        border-radius: 7px;
        background: var(--vscode-editor-background, #ffffff);
        border: 1px solid var(--escurel-border);
        font-size: 0.9em;
      }

      .reason-label {
        font-size: 0.76em;
        font-weight: 700;
        text-transform: uppercase;
        letter-spacing: 0.04em;
        color: var(--escurel-muted);
        margin-right: 6px;
      }

      .actions {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
        flex: none;
      }

      button {
        font: inherit;
        padding: 5px 11px;
        border-radius: 7px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-button-secondaryBackground);
        color: var(--vscode-button-secondaryForeground);
        cursor: pointer;
        white-space: nowrap;
      }

      button.primary {
        background: var(--vscode-button-background, #0b4f4a);
        color: var(--vscode-button-foreground, #ffffff);
        border-color: transparent;
        font-weight: 600;
      }

      button.ghost {
        background: transparent;
        border-color: var(--escurel-border);
        color: var(--escurel-muted);
        font-size: 0.88em;
      }

      button.ghost:hover:not(:disabled) {
        color: var(--vscode-foreground, #0f172a);
        background: var(--vscode-list-hoverBackground, #f1f5f9);
      }

      button:disabled {
        opacity: 0.55;
        cursor: not-allowed;
      }

      .banner {
        padding: 7px 11px;
        border-radius: 7px;
        border: 1px solid var(--escurel-border);
        font-size: 0.88em;
      }

      .banner.error {
        border-color: var(--vscode-errorForeground, #b91c1c);
        color: var(--vscode-errorForeground, #b91c1c);
      }

      .banner.warn {
        color: var(--vscode-editorWarning-foreground, #92400e);
        background: color-mix(in srgb, var(--vscode-editorWarning-foreground, #b45309) 14%, var(--vscode-editor-background, #ffffff));
        border-color: color-mix(in srgb, var(--vscode-editorWarning-foreground, #b45309) 42%, transparent);
        font-weight: 600;
      }

      .draft-viz-notice {
        padding: 7px 11px;
        border-radius: 7px;
        border: 1px solid var(--escurel-border);
        border-left: 3px solid var(--vscode-editorInfo-foreground, #0b4f4a);
        background: var(--vscode-editorWidget-background, #f8fafc);
        color: var(--vscode-foreground, #0f172a);
        font-size: 0.86em;
      }

      .fields-grid {
        display: grid;
        grid-template-columns: repeat(auto-fit, minmax(200px, 1fr));
        gap: 8px;
      }

      .field-card {
        padding: 8px 10px;
        border: 1px solid var(--escurel-border);
        border-radius: 7px;
        background: var(--vscode-editor-background, #ffffff);
        display: flex;
        flex-direction: column;
        gap: 3px;
        min-width: 0;
      }

      .field-card.changed {
        border-color: color-mix(in srgb, var(--vscode-editorWarning-foreground, #b45309) 45%, transparent);
        background: color-mix(in srgb, var(--vscode-editorWarning-foreground, #b45309) 12%, var(--vscode-editor-background, #ffffff));
      }

      .field-card.added {
        border-color: color-mix(in srgb, var(--vscode-charts-green, #15803d) 42%, transparent);
        background: color-mix(in srgb, var(--vscode-charts-green, #15803d) 12%, var(--vscode-editor-background, #ffffff));
      }

      .field-card.removed {
        border-color: color-mix(in srgb, var(--vscode-errorForeground, #b91c1c) 45%, transparent);
        background: color-mix(in srgb, var(--vscode-errorForeground, #b91c1c) 12%, var(--vscode-editor-background, #ffffff));
      }

      .field-label {
        font-size: 0.76em;
        font-weight: 600;
        color: var(--escurel-muted);
      }

      .field-value {
        font-size: 0.9em;
        overflow-wrap: anywhere;
      }

      .field-from {
        text-decoration: line-through;
        color: var(--vscode-errorForeground, #991b1b);
        margin-right: 6px;
      }

      .field-to {
        font-weight: 600;
        color: var(--vscode-charts-green, #166534);
      }

      .edit-panel {
        border: 1px solid var(--escurel-border);
        border-radius: 9px;
        background: var(--vscode-editor-background, #ffffff);
        padding: 12px;
        display: flex;
        flex-direction: column;
        gap: 10px;
      }

      .edit-grid {
        display: grid;
        grid-template-columns: repeat(auto-fit, minmax(210px, 1fr));
        gap: 8px 12px;
      }

      .edit-field {
        display: flex;
        flex-direction: column;
        gap: 3px;
      }

      .edit-field label {
        font-size: 0.78em;
        font-weight: 600;
        color: var(--escurel-muted);
      }

      .edit-field input {
        font: inherit;
        font-size: 0.9em;
        padding: 5px 8px;
        border-radius: 6px;
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        background: var(--vscode-input-background, #ffffff);
        color: var(--vscode-input-foreground, #0f172a);
        box-sizing: border-box;
      }

      .edit-field input.is-dirty {
        border-color: #0b6b63;
        background: color-mix(in srgb, #0b6b63 6%, var(--vscode-input-background, #ffffff));
      }

      .section-heading {
        font-size: 0.74em;
        font-weight: 700;
        text-transform: uppercase;
        letter-spacing: 0.04em;
        color: var(--escurel-muted);
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
      }

      .tabs {
        display: flex;
        gap: 6px;
        border-bottom: 1px solid var(--escurel-border);
        padding-bottom: 8px;
      }

      .tab-btn {
        padding: 4px 10px;
        border-radius: 6px;
        border: 1px solid transparent;
        background: transparent;
        color: var(--escurel-muted);
        font-size: 0.86em;
        font-weight: 600;
      }

      .tab-btn.active {
        background: color-mix(in srgb, var(--vscode-textLink-foreground, #0b4f4a) 14%, var(--vscode-editor-background, #ffffff));
        color: var(--vscode-textLink-foreground, #0b4f4a);
        border-color: color-mix(in srgb, var(--vscode-textLink-foreground, #0b4f4a) 38%, transparent);
      }

      .block-card {
        border: 1px solid var(--escurel-border);
        border-radius: 7px;
        padding: 10px 12px;
        background: var(--vscode-editor-background, #ffffff);
      }

      .block-head {
        display: flex;
        align-items: center;
        gap: 8px;
        font-size: 0.82em;
        font-weight: 600;
        color: var(--escurel-muted);
        margin-bottom: 5px;
      }

      .kind-pill {
        font-size: 0.85em;
        padding: 1px 7px;
        border-radius: 999px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #f8fafc);
        color: var(--vscode-foreground, #0f172a);
      }

      .kind-pill.insert {
        color: var(--vscode-charts-green, #166534);
        border-color: color-mix(in srgb, var(--vscode-charts-green, #166534) 45%, transparent);
        background: color-mix(in srgb, var(--vscode-charts-green, #166534) 12%, var(--vscode-editor-background, #ffffff));
      }

      .kind-pill.delete {
        color: var(--vscode-errorForeground, #991b1b);
        border-color: color-mix(in srgb, var(--vscode-errorForeground, #991b1b) 45%, transparent);
        background: color-mix(in srgb, var(--vscode-errorForeground, #991b1b) 12%, var(--vscode-editor-background, #ffffff));
      }

      .kind-pill.replace {
        color: var(--vscode-editorWarning-foreground, #92400e);
        border-color: color-mix(in srgb, var(--vscode-editorWarning-foreground, #b45309) 45%, transparent);
        background: color-mix(in srgb, var(--vscode-editorWarning-foreground, #b45309) 14%, var(--vscode-editor-background, #ffffff));
      }

      .block-body {
        white-space: pre-wrap;
        overflow-wrap: anywhere;
        font-size: 0.9em;
        line-height: 1.45;
      }

      .block-body.md {
        white-space: normal;
      }

      .block-body.md > :first-child {
        margin-top: 0;
      }

      .block-body.md > :last-child {
        margin-bottom: 0;
      }

      .preview-card {
        padding: 12px 15px;
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        background: var(--vscode-editor-background, #ffffff);
        line-height: 1.5;
      }

      details.diff-disclosure {
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        padding: 8px 11px;
        background: var(--vscode-sideBar-background, #f8fafc);
      }

      details.diff-disclosure > summary {
        cursor: pointer;
        font-size: 0.86em;
        font-weight: 600;
        color: var(--escurel-muted);
        user-select: none;
      }

      .diff-content {
        margin-top: 10px;
        display: flex;
        flex-direction: column;
        gap: 8px;
      }

      .diff-content pre {
        margin: 0;
        padding: 10px;
        border-radius: 6px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-textCodeBlock-background, #f1f5f9);
        overflow: auto;
        white-space: pre-wrap;
        font-size: 0.84em;
      }

      .tech-meta {
        margin: 0;
        font-size: 0.82em;
        color: var(--escurel-muted);
        display: grid;
        grid-template-columns: max-content 1fr;
        gap: 2px 10px;
      }

      .tech-meta dt {
        font-weight: 600;
      }

      .tech-meta dd {
        margin: 0;
        font-family: var(--vscode-editor-font-family, ui-monospace, SFMono-Regular, monospace);
        overflow-wrap: anywhere;
      }

      /* ── Material Design 3 mobile rules (48×48dp targets, 8dp gaps, rem scaling) ── */
      :host([compact-mobile]) {
        font-size: 1rem;
      }
      :host([compact-mobile]) .headline {
        font-family: var(--font-display, Georgia, serif);
        font-size: 1.25rem;
        line-height: 1.3;
      }
      :host([compact-mobile]) .verdict-pill,
      :host([compact-mobile]) .reason-label,
      :host([compact-mobile]) .field-label,
      :host([compact-mobile]) .block-kind,
      :host([compact-mobile]) .kind-pill,
      :host([compact-mobile]) .tech-meta,
      :host([compact-mobile]) .tech-meta dt,
      :host([compact-mobile]) .tech-meta dd,
      :host([compact-mobile]) .chip {
        font-size: 0.75rem;
        line-height: 1.3;
      }
      :host([compact-mobile]) .meta,
      :host([compact-mobile]) .reason-callout,
      :host([compact-mobile]) .block-title,
      :host([compact-mobile]) .block-preview,
      :host([compact-mobile]) .diff-content pre,
      :host([compact-mobile]) details.diff-disclosure > summary {
        font-size: 0.875rem;
        line-height: 1.45;
      }
      :host([compact-mobile]) .summary,
      :host([compact-mobile]) .field-val,
      :host([compact-mobile]) .val-from,
      :host([compact-mobile]) .val-to,
      :host([compact-mobile]) .val-arrow,
      :host([compact-mobile]) .preview-card {
        font-size: 1rem;
        line-height: 1.45;
      }
      :host([compact-mobile]) .field-label {
        color: var(--vscode-foreground, #0f172a);
        opacity: 0.85;
      }
      :host([compact-mobile]) button,
      :host([compact-mobile]) details.diff-disclosure > summary {
        min-height: 48px;
        min-width: 48px;
        padding: 10px 14px;
        font-size: 0.9375rem;
        border-radius: 12px;
      }
      :host([compact-mobile]) .hero-top {
        flex-wrap: wrap;
      }
      :host([compact-mobile]) .actions,
      :host([compact-mobile]) .tabs,
      :host([compact-mobile]) .sub-tabs,
      :host([compact-mobile]) .card-actions {
        gap: 8px;
        flex-wrap: wrap;
        max-width: 100%;
        width: 100%;
        flex: 1 1 100%;
      }
      :host([compact-mobile]) .actions {
        display: grid;
        grid-template-columns: repeat(2, minmax(0, 1fr));
        gap: 8px;
        width: 100%;
        flex: 1 1 100%;
      }
      :host([compact-mobile]) button.draft-approve {
        grid-column: 1 / -1;
        grid-row: 1;
        order: 0;
        width: 100%;
      }
      :host([compact-mobile]) button.ghost {
        color: var(--vscode-foreground, #0f172a);
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        background: var(--vscode-editor-background, #ffffff);
        width: 100%;
      }
      :host([compact-mobile]) button.draft-discard {
        margin-left: 0;
        width: 100%;
      }
      :host([compact-mobile]) .reject-confirm-row {
        grid-column: 1 / -1;
        display: grid;
        grid-template-columns: repeat(2, minmax(0, 1fr));
        gap: 8px;
        width: 100%;
      }
      :host([compact-mobile]) .sr-only {
        position: absolute;
        width: 1px;
        height: 1px;
        overflow: hidden;
        clip-path: inset(50%);
        white-space: nowrap;
      }
      .reject-confirm-row {
        display: inline-flex;
        align-items: center;
        gap: 8px;
        flex-wrap: wrap;
      }
      button.danger-solid {
        background: var(--escurel-danger-solid-bg, #b91c1c);
        color: var(--escurel-danger-solid-fg, #ffffff);
        border-color: transparent;
        font-weight: 600;
      }
      button.draft-discard {
        color: var(--vscode-errorForeground, #b91c1c);
        border-color: color-mix(in srgb, var(--vscode-errorForeground, #b91c1c) 55%, transparent);
      }
    `]}willUpdate(e){if(e.has("draft")||e.has("diff")){let t=`${this.draft?.draft_id??""}::${this.draft?.content_sha256??""}`;if(t!==this.lastDraftKey&&(this.lastDraftKey=t,this.resetEditState(),this.draft)){let n=ze(this.draft,this.diff,this.targetTitle);this.activeTab=n.defaultTab}}}resetEditState(){this.editOpen=!1,this.confirmingDiscard=!1;let e=this.draft?Yn(this.draft.content??""):[],t={},n=[];for(let s of e)s.key in t||n.push(s.key),t[s.key]=s.value;this.fieldOrder=n,this.originalFields=t,this.fieldDrafts={...t},this.cachedEditedKey="",this.cachedEditedContent=void 0}get dirtyEdits(){let e={};for(let t of this.fieldOrder){let n=this.fieldDrafts[t]??"",s=this.originalFields[t]??"";n!==s&&(e[t]=n)}return e}getEditedContent(){if(!this.draft)return;let e=this.dirtyEdits;if(Object.keys(e).length===0)return;let t=`${this.lastDraftKey}::${JSON.stringify(e)}`;if(t===this.cachedEditedKey)return this.cachedEditedContent;let n=Xn(this.draft.content??"",e);return this.cachedEditedKey=t,this.cachedEditedContent=n,n}emitApprove(){if(!this.draft||this.busy)return;let e=this.getEditedContent();this.dispatchEvent(new CustomEvent("draft-approve",{detail:{draft:this.draft,...e!==void 0?{editedContent:e}:{}},bubbles:!0,composed:!0}))}emitDiscard(){!this.draft||this.busy||this.dispatchEvent(new CustomEvent("draft-discard",{detail:{draft:this.draft},bubbles:!0,composed:!0}))}onDraftTabKey(e){if(e.key!=="ArrowLeft"&&e.key!=="ArrowRight")return;e.preventDefault();let t=this.activeTab==="changes"?"preview":"changes";this.activeTab=t,this.updateComplete.then(()=>{this.renderRoot.querySelector(`#draft-tab-${t}`)?.focus()})}formatAuthor(e){let t=(e??"").trim();if(!t||t==="anonymous")return"Local agent";if(t==="agent:assistant")return"Assistant";if(t.startsWith("agent:")){let n=t.slice(6).replace(/[_-]+/g," ").trim();return n?n.charAt(0).toUpperCase()+n.slice(1):"Assistant"}return t}formatDraftTime(e){if(!e)return"";if(this.compactMobile){let t=new Date(e);if(!Number.isNaN(t.getTime()))return t.toLocaleString(void 0,{month:"short",day:"numeric",hour:"2-digit",minute:"2-digit",hour12:!1})}return de(e)}render(){let e=this.draft;if(!e)return c;let t=ze(e,this.diff,this.targetTitle),n=this.diff?sr(this.diff):void 0,s=this.formatAuthor(e.author),a=this.dirtyEdits,l=Object.keys(a).length>0,d=l?"Approve with edit":t.approveLabel,p=n?n.frontmatterChanges.length:t.keyFields.length,h=n?ul(n.blockChanges.map(y=>y.preview)):t.renderedBody?t.renderedBody.split(/\r?\n/).length:0,u=`Diff (${p} field${p===1?"":"s"} \xB7 ${h} line${h===1?"":"s"})`,f=!!t.renderedBody,m=f&&ft(t.renderedBody),x=!t.isNewPage&&t.blockChanges.length>0,k=this.activeTab==="changes"&&!x&&f?"preview":this.activeTab;return o`
      <div class="card" data-draft-review=${e.draft_id}>
        <section class=${`hero is-${t.verdict}`} aria-label="Approval brief">
          <div class="hero-top">
            <div class="hero-main">
              <div class="verdict-row">
                <span class=${`verdict-pill is-${t.verdict}`}>${t.verdictLabel}</span>
                <span class="muted">
                  Proposed by ${s}${e.created_at?` \xB7 ${this.formatDraftTime(e.created_at)}`:""}
                </span>
              </div>
              <h2 class="headline">${t.headline}</h2>
              <p class="impact">${t.effectSummary}</p>
            </div>
            <div class="actions">
              ${this.fieldOrder.length>0?o`<button
                    type="button"
                    class="ghost"
                    data-action="toggle-edit"
                    aria-expanded=${this.editOpen?"true":"false"}
                    ?disabled=${this.busy}
                    @click=${()=>{this.editOpen=!this.editOpen}}
                  >
                    ${this.editOpen?"Done editing":"Correct a field"}
                  </button>`:c}
              <button
                type="button"
                class="primary draft-approve"
                ?disabled=${this.busy}
                @click=${()=>this.emitApprove()}
              >
                ${this.busy&&this.busyAction==="approve"?o`<span class="escurel-spinner" aria-hidden="true"></span>Approving…`:d}
              </button>
              ${this.confirmingDiscard?o`<span class="reject-confirm-row" role="group" aria-label="Confirm reject">
                    <button
                      type="button"
                      class="ghost"
                      ?disabled=${this.busy}
                      @click=${()=>{this.confirmingDiscard=!1}}
                    >
                      Cancel
                    </button>
                    <button
                      type="button"
                      class="danger-solid"
                      ?disabled=${this.busy}
                      @click=${()=>{this.confirmingDiscard=!1,this.emitDiscard()}}
                    >
                      Confirm reject
                    </button>
                  </span>`:o`<button
                    type="button"
                    class="draft-discard"
                    ?disabled=${this.busy}
                    @click=${()=>{this.compactMobile?this.confirmingDiscard=!0:this.emitDiscard()}}
                  >
                    ${this.busy&&this.busyAction==="discard"?o`<span class="escurel-spinner" aria-hidden="true"></span>Rejecting…`:"Reject"}
                  </button>`}
            </div>
          </div>
          ${t.reason?o`<div class="reason-callout">
                <span class="reason-label">Why</span>
                <span>${t.reason}</span>
              </div>`:c}
        </section>

        ${this.diffError?o`<div class="banner error" role="alert">
              Could not load diff: ${this.diffError} Review the proposed Markdown below.
            </div>`:c}
        ${t.baseMoved?o`<div class="banner warn">Target changed since draft — promotion may need a merge.</div>`:c}
        ${m?o`<div class="draft-viz-notice" role="note">
              Live visualization preview is disabled for unapproved drafts.
            </div>`:c}

        ${this.editOpen&&this.fieldOrder.length>0?o`<section class="edit-panel" aria-label="Correct draft fields">
              <div class="section-heading">
                <span>Correct a field</span>
                ${l?o`<button
                      type="button"
                      class="ghost"
                      @click=${()=>{this.fieldDrafts={...this.originalFields}}}
                    >
                      Reset edits
                    </button>`:c}
              </div>
              <div class="edit-grid">
                ${this.fieldOrder.map(y=>o`
                    <div class="edit-field">
                      <label for=${`draft-edit-${e.draft_id}-${y}`}>${y}</label>
                      <input
                        id=${`draft-edit-${e.draft_id}-${y}`}
                        type="text"
                        class=${a[y]!==void 0?"is-dirty":""}
                        data-edit-field=${y}
                        .value=${this.fieldDrafts[y]??""}
                        @input=${b=>{this.fieldDrafts={...this.fieldDrafts,[y]:b.target.value}}}
                      />
                    </div>
                  `)}
              </div>
            </section>`:c}

        ${t.keyFields.length?o`<div class="fields-grid">
              ${t.keyFields.map(y=>o`
                  <div class=${`field-card ${y.kind}`}>
                    <span class="field-label" title=${y.key}>${y.label}</span>
                    <span class="field-value">
                      ${y.kind==="changed"?o`<span class="sr-only">changed from </span><del class="field-from">${dt(y.key,y.fromText)||"\u2014"}</del><span class="sr-only"> to </span><ins class="field-to" style="text-decoration: none;">→ ${dt(y.key,y.toText)||"\u2014"}</ins>`:y.kind==="removed"?o`<span class="sr-only">removed </span><del class="field-from">${dt(y.key,y.fromText)||"\u2014"}</del>`:y.kind==="added"?o`<span class="sr-only">added </span><ins class="field-to" style="text-decoration: none;">+ ${dt(y.key,y.toText)||"\u2014"}</ins>`:o`${dt(y.key,y.toText)||"\u2014"}`}
                    </span>
                  </div>
                `)}
            </div>`:c}

        ${x||f?o`
              ${x&&f?o`<div class="tabs" role="tablist" aria-label="Draft content view" @keydown=${this.onDraftTabKey}>
                    <button
                      type="button"
                      id="draft-tab-changes"
                      role="tab"
                      aria-controls="draft-panel-changes"
                      tabindex=${k==="changes"?"0":"-1"}
                      aria-selected=${k==="changes"?"true":"false"}
                      class=${`tab-btn${k==="changes"?" active":""}`}
                      @click=${()=>{this.activeTab="changes"}}
                    >
                      Changes (${t.blockChanges.length})
                    </button>
                    <button
                      type="button"
                      id="draft-tab-preview"
                      role="tab"
                      aria-controls="draft-panel-preview"
                      tabindex=${k==="preview"?"0":"-1"}
                      aria-selected=${k==="preview"?"true":"false"}
                      class=${`tab-btn${k==="preview"?" active":""}`}
                      @click=${()=>{this.activeTab="preview"}}
                    >
                      Preview
                    </button>
                  </div>`:c}
              ${k==="changes"&&x?o`<div id="draft-panel-changes" role="tabpanel" aria-labelledby="draft-tab-changes">${t.blockChanges.map(y=>o`
                      <div class="block-card">
                        <div class="block-head">
                          <span class=${`kind-pill ${y.kind}`}>${y.kindLabel}</span>
                          <span>${y.anchor}</span>
                        </div>
                        <div class="block-body md">${ee(y.preview)}</div>
                      </div>
                    `)}</div>`:f?o`<div id="draft-panel-preview" role="tabpanel" aria-labelledby="draft-tab-preview" class="preview-card md">${ee(t.renderedBody)}</div>`:c}
            `:c}

        <details class="diff-disclosure">
          <summary>${u}</summary>
          <div class="diff-content">
            ${n&&n.frontmatterChanges.length?o`<div class="fields-grid">
                  ${n.frontmatterChanges.map(y=>o`
                      <div class=${`field-card ${y.kind}`}>
                        <span class="field-label">${y.key}</span>
                        <span class="field-value">
                          ${y.kind==="changed"?o`<span class="field-from">${y.fromText||"\u2014"}</span><span class="field-to">→ ${y.toText||"\u2014"}</span>`:y.kind==="removed"?o`<span class="field-from">${y.fromText||"\u2014"}</span>`:o`<span class="field-to">+ ${y.toText||"\u2014"}</span>`}
                        </span>
                      </div>
                    `)}
                </div>`:c}
            <dl class="tech-meta">
              <dt>Target</dt>
              <dd>${e.target_page_id}</dd>
              <dt>Draft ID</dt>
              <dd>${e.draft_id}</dd>
              ${e.base_sha256?o`<dt>Base SHA</dt><dd>${e.base_sha256.slice(0,16)}</dd>`:c}
            </dl>
            <pre>${l?this.getEditedContent():e.content}</pre>
          </div>
        </details>
      </div>
    `}};g([w({attribute:!1})],pe.prototype,"draft",2),g([w({attribute:!1})],pe.prototype,"diff",2),g([w({type:String})],pe.prototype,"targetTitle",2),g([w({type:String})],pe.prototype,"diffError",2),g([w({type:Boolean})],pe.prototype,"busy",2),g([w({type:String})],pe.prototype,"busyAction",2),g([w({type:Boolean,attribute:"compact-mobile",reflect:!0})],pe.prototype,"compactMobile",2),g([v()],pe.prototype,"editOpen",2),g([v()],pe.prototype,"fieldOrder",2),g([v()],pe.prototype,"originalFields",2),g([v()],pe.prototype,"fieldDrafts",2),g([v()],pe.prototype,"activeTab",2),g([v()],pe.prototype,"confirmingDiscard",2);customElements.get("escurel-draft-review")||customElements.define("escurel-draft-review",pe);var $e=class extends L{constructor(){super(...arguments);this.active=!1;this.variant="list";this.label="Loading\u2026";this.rows=3;this.delayMs=200;this.slowMs=1e4;this.showRetry=!0;this.visible=!1;this.slow=!1}static{this.styles=[N,B`
      :host {
        display: block;
      }
      :host(:not([active])) {
        display: none;
      }
      :host([variant='inline']) {
        display: inline-flex;
        align-items: center;
        gap: 6px;
      }
      @keyframes escurel-shimmer {
        0% {
          background-position: -200% 0;
        }
        100% {
          background-position: 200% 0;
        }
      }
      .skeleton-list {
        display: flex;
        flex-direction: column;
        gap: 10px;
        padding: 12px 0;
      }
      .skeleton-row {
        display: flex;
        flex-direction: column;
        gap: 8px;
        padding: 14px 16px;
        border-radius: 12px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #f8fafc);
      }
      .skeleton-bar {
        height: 12px;
        border-radius: 999px;
        background: linear-gradient(
          90deg,
          color-mix(in srgb, var(--vscode-foreground, #0f172a) 8%, transparent) 25%,
          color-mix(in srgb, var(--vscode-foreground, #0f172a) 16%, transparent) 50%,
          color-mix(in srgb, var(--vscode-foreground, #0f172a) 8%, transparent) 75%
        );
        background-size: 200% 100%;
        animation: escurel-shimmer 1.35s ease-in-out infinite;
      }
      .skeleton-bar.title {
        height: 15px;
        width: 58%;
      }
      .skeleton-bar.sub {
        height: 11px;
        width: 82%;
      }
      .skeleton-bar.short {
        width: 38%;
      }
      .skeleton-detail {
        display: flex;
        flex-direction: column;
        gap: 12px;
        padding: 16px 0;
      }
      .skeleton-detail .skeleton-bar.heading {
        height: 22px;
        width: 65%;
      }
      .inline-wrap {
        display: inline-flex;
        align-items: center;
        gap: 6px;
        font-size: 0.875rem;
        color: var(--escurel-muted);
      }
      .slow-card {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 10px;
        padding: 12px 14px;
        margin: 8px 0;
        border-radius: 12px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #f8fafc);
        color: var(--vscode-foreground, #0f172a);
        font-size: 0.9375rem;
      }
      .slow-btn {
        min-height: 44px;
        min-width: 48px;
        padding: 8px 14px;
        border-radius: 10px;
        border: 1px solid var(--vscode-focusBorder, #0b5d56);
        background: transparent;
        color: var(--vscode-textLink-foreground, #0b5d56);
        font-weight: 600;
      }
      .sr-only {
        position: absolute;
        width: 1px;
        height: 1px;
        overflow: hidden;
        clip-path: inset(50%);
        white-space: nowrap;
      }
      @media (prefers-reduced-motion: reduce) {
        .skeleton-bar {
          animation: none;
        }
      }
    `]}clearTimers(){this.delayTimer!==void 0&&(window.clearTimeout(this.delayTimer),this.delayTimer=void 0),this.slowTimer!==void 0&&(window.clearTimeout(this.slowTimer),this.slowTimer=void 0)}restartTimers(){this.clearTimers(),this.slow=!1,this.delayMs<=0?this.visible=!0:(this.visible=!1,this.delayTimer=window.setTimeout(()=>{this.delayTimer=void 0,this.active&&(this.visible=!0)},this.delayMs)),this.slowMs>0&&(this.slowTimer=window.setTimeout(()=>{this.slowTimer=void 0,this.active&&(this.visible=!0,this.slow=!0)},this.slowMs))}connectedCallback(){super.connectedCallback(),this.active&&this.restartTimers()}disconnectedCallback(){this.clearTimers(),super.disconnectedCallback()}updated(e){e.has("active")&&(this.active?this.restartTimers():(this.clearTimers(),this.visible=!1,this.slow=!1))}emitRetry(){this.dispatchEvent(new CustomEvent("escurel-retry",{bubbles:!0,composed:!0}))}render(){if(!this.active||!this.visible)return c;if(this.slow)return o`
        <div class="slow-card" role="status" aria-live="polite">
          <span>This is taking longer than usual.</span>
          ${this.showRetry?o`<button type="button" class="slow-btn" @click=${()=>this.emitRetry()}>
                Try again
              </button>`:c}
        </div>
      `;if(this.variant==="bar")return o`<div
        class="escurel-progress-bar"
        role="progressbar"
        aria-label=${this.label}
        aria-busy="true"
      ></div>`;if(this.variant==="inline")return o`<span class="inline-wrap" role="status" aria-live="polite" aria-busy="true">
        <span class="escurel-spinner" aria-hidden="true"></span>
        <span>${this.label}</span>
      </span>`;if(this.variant==="detail")return o`<div class="skeleton-detail" role="status" aria-live="polite" aria-busy="true">
        <span class="sr-only">${this.label}</span>
        <div class="skeleton-bar heading"></div>
        <div class="skeleton-bar"></div>
        <div class="skeleton-bar sub"></div>
        <div class="skeleton-bar"></div>
        <div class="skeleton-bar short"></div>
      </div>`;let e=Math.max(1,Math.min(6,this.rows));return o`<div class="skeleton-list" role="status" aria-live="polite" aria-busy="true">
      <span class="sr-only">${this.label}</span>
      ${Array.from({length:e},()=>o`
        <div class="skeleton-row" aria-hidden="true">
          <div class="skeleton-bar title"></div>
          <div class="skeleton-bar sub"></div>
        </div>
      `)}
    </div>`}};g([w({type:Boolean,reflect:!0})],$e.prototype,"active",2),g([w({type:String,reflect:!0})],$e.prototype,"variant",2),g([w({type:String})],$e.prototype,"label",2),g([w({type:Number})],$e.prototype,"rows",2),g([w({type:Number,attribute:"delay-ms"})],$e.prototype,"delayMs",2),g([w({type:Number,attribute:"slow-ms"})],$e.prototype,"slowMs",2),g([w({type:Boolean,attribute:"show-retry"})],$e.prototype,"showRetry",2),g([v()],$e.prototype,"visible",2),g([v()],$e.prototype,"slow",2);customElements.get("escurel-loading-state")||customElements.define("escurel-loading-state",$e);var Qr=null,hr=null;function Jn(r){Qr=r}function Et(){if(typeof customElements<"u"&&customElements.get("escurel-markdown-editor"))return Promise.resolve(!0);if(!Qr)return Promise.resolve(!1);if(!hr){let r=Qr;hr=Promise.resolve().then(()=>r()).then(()=>!!(typeof customElements<"u"&&customElements.get("escurel-markdown-editor"))).catch(()=>(hr=null,!1))}return hr}var Zn="escurel:explorer-rail-open",pl=1040,Yr=()=>we`<svg viewBox="0 0 16 16" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  <rect x="2" y="2.5" width="12" height="11" rx="1.6" />
  <line x1="10.2" y1="2.5" x2="10.2" y2="13.5" />
</svg>`,F=class extends L{constructor(){super(...arguments);this.hostCapabilities=[];this.showDraftsInSidebar=!1;this.compactMobile=!1;this.skills=[];this.instancesBySkill={};this.expandedSkills={};this.loadedSkills={};this.loadingSkills={};this.drafts=[];this.canListDrafts=!1;this.canDeletePage=!0;this.deleting=!1;this.searchQuery="";this.searchHits=[];this.searching=!1;this.activeView={kind:"home"};this.recentRuns=[];this.contextOpen=!1;this.isWideViewport=!1;this.mobileDetailOpen=!1;this.rawMode=!1;this.rawContent="";this.saving=!1;this.loadingPage=!1;this.loadingLink=!1;this.inFlightPageId="";this.statusMessage="";this.errorMessage="";this.loaded=!1;this.runtimes=[];this.vizRequestGeneration=0;this.loadGeneration=0;this.bootstrapGeneration=0;this.searchGeneration=0;this.rawBaseline="";this.deciding=!1;this.confirmDiscard=!1;this.diffError="";this.failedSkills=new Set;this.draftsFailed=!1;this.onWindowKeydown=e=>{e.key==="Escape"&&(this.closeOverflowMenus(),(!this.isWideViewport||this.compactMobile)&&this.contextOpen&&(this.contextOpen=!1))};this.onColorSchemeChange=()=>{this.scheduleVizRefreshIfChanged()}}static{this.properties={transport:{attribute:!1},initialPageId:{type:String},initialSkillId:{type:String},initialDraftId:{type:String},hostCapabilities:{attribute:!1},showDraftsInSidebar:{type:Boolean},compactMobile:{type:Boolean,attribute:"compact-mobile",reflect:!0}}}get activePageId(){return this.activeView.kind==="page"?this.activeView.pageId:void 0}static{this.styles=[N,Ne,B`
      :host {
        display: block;
        position: relative;
        container-type: inline-size;
        height: 100%;
        min-height: 480px;
        box-sizing: border-box;
        background: var(--vscode-editor-background, #FFFFFF);
        color: var(--vscode-foreground, #0F172A);
      }
      .shell {
        display: grid;
        position: relative;
        grid-template-columns: 244px minmax(0, 1fr);
        height: 100%;
        min-height: 480px;
      }
      .shell.context-open {
        grid-template-columns: 244px minmax(0, 1fr) 272px;
      }
      .pane-catalogue {
        border-right: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #F8FAFC);
        padding: 12px;
        overflow: auto;
        display: flex;
        flex-direction: column;
        gap: 12px;
      }
      .pane-document {
        overflow: auto;
        min-width: 0;
        display: flex;
        flex-direction: column;
      }
      .doc-measure {
        width: 100%;
        max-width: 960px;
        margin-inline: auto;
        box-sizing: border-box;
      }
      .pane-context {
        display: none;
        border-left: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #F8FAFC);
        padding: 0;
        overflow: auto;
        min-width: 0;
        overflow-wrap: anywhere;
        flex-direction: column;
      }
      .shell.context-open .pane-context {
        display: flex;
      }
      .pane-context escurel-run-rail {
        flex: 1 0 auto;
      }
      .draft-item .tag {
        flex-shrink: 0;
        font-size: 0.72em;
        padding: 0 6px;
        border-radius: 999px;
        border: 1px solid var(--escurel-border);
        color: var(--escurel-muted);
      }
      .context-toggle {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        white-space: nowrap;
        flex-shrink: 0;
        width: 28px;
        height: 26px;
        padding: 0;
        border-radius: 6px;
        border: 1px solid transparent;
        background: transparent;
        color: var(--escurel-muted);
      }
      .context-toggle:hover {
        background: var(--vscode-list-hoverBackground, #F1F5F9);
        color: var(--vscode-foreground, #0F172A);
      }
      .context-toggle[aria-expanded='true'] {
        background: color-mix(in srgb, var(--vscode-focusBorder, #0B4F4A) 10%, transparent);
        border-color: color-mix(in srgb, var(--vscode-focusBorder, #0B4F4A) 28%, transparent);
        color: var(--vscode-focusBorder, #0B4F4A);
      }
      .doc-segmented {
        display: inline-flex;
        padding: 2px;
        border-radius: 7px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #F8FAFC);
        flex-shrink: 0;
      }
      .doc-segmented button {
        border: 1px solid transparent;
        border-radius: 5px;
        background: transparent;
        color: var(--escurel-muted);
        padding: 2px 9px;
        font-size: 12px;
        font-weight: 500;
        line-height: 1.4;
      }
      .doc-segmented button[aria-pressed='true'] {
        background: var(--vscode-editor-background, #FFFFFF);
        border-color: var(--escurel-border);
        color: var(--vscode-foreground, #0F172A);
        font-weight: 600;
        box-shadow: 0 1px 2px color-mix(in srgb, #0F172A 6%, transparent);
      }
      details.doc-overflow {
        position: relative;
        flex-shrink: 0;
      }
      details.doc-overflow > summary {
        list-style: none;
        cursor: pointer;
        width: 28px;
        height: 26px;
        border-radius: 6px;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        color: var(--escurel-muted);
        font-size: 15px;
        line-height: 1;
        user-select: none;
      }
      details.doc-overflow > summary::-webkit-details-marker {
        display: none;
      }
      details.doc-overflow > summary:hover,
      details.doc-overflow[open] > summary {
        background: var(--vscode-list-hoverBackground, #F1F5F9);
        color: var(--vscode-foreground, #0F172A);
      }
      .doc-overflow-menu {
        position: absolute;
        top: calc(100% + 4px);
        right: 0;
        z-index: 30;
        min-width: 156px;
        padding: 4px;
        border-radius: 8px;
        border: 1px solid var(--vscode-menu-border, var(--escurel-border));
        background: var(--vscode-menu-background, #FFFFFF);
        box-shadow: 0 8px 24px rgba(15, 23, 42, 0.14);
        display: flex;
        flex-direction: column;
        gap: 2px;
      }
      .doc-overflow-menu button {
        width: 100%;
        text-align: left;
        border: none;
        border-radius: 5px;
        padding: 5px 9px;
        font-size: 12.5px;
        background: transparent;
        color: var(--vscode-menu-foreground, #0F172A);
      }
      .doc-overflow-menu button:hover:not(:disabled) {
        background: var(--vscode-menu-selectionBackground, #F1F5F9);
      }
      .doc-overflow-menu button.danger {
        color: var(--vscode-errorForeground, #B91C1C);
      }
      .doc-overflow-menu button.danger:hover:not(:disabled) {
        background: color-mix(in srgb, var(--vscode-errorForeground, #B91C1C) 9%, transparent);
      }
      .wikilink-chip {
        display: inline-flex;
        align-items: center;
        gap: 4px;
        padding: 1px 7px;
        margin: 1px 4px 1px 0;
        border-radius: 999px;
        border: 1px solid color-mix(in srgb, var(--vscode-textLink-foreground, #0B4F4A) 38%, transparent);
        background: color-mix(in srgb, var(--vscode-textLink-foreground, #0B4F4A) 14%, var(--vscode-editor-background, #FFFFFF));
        color: var(--vscode-textLink-foreground, #0B4F4A);
        font: inherit;
        font-size: 0.88em;
        font-weight: 500;
        cursor: pointer;
      }
      .wikilink-chip:hover {
        background: color-mix(in srgb, var(--vscode-textLink-foreground, #0B4F4A) 22%, var(--vscode-editor-background, #FFFFFF));
      }
      .drafts-section.is-urgent {
        padding-bottom: 10px;
        border-bottom: 1px solid var(--escurel-border);
      }
      .drafts-section.is-urgent .count-badge {
        background: color-mix(in srgb, var(--vscode-editorWarning-foreground, #92400E) 14%, var(--vscode-sideBar-background, #F8FAFC));
        color: var(--vscode-editorWarning-foreground, #92400E);
        border-color: color-mix(in srgb, var(--vscode-editorWarning-foreground, #92400E) 42%, transparent);
        font-weight: 700;
      }
      .mobile-back-btn {
        display: none;
        align-items: center;
        gap: 4px;
        height: 28px;
        padding: 0 8px;
        border-radius: 6px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #F8FAFC);
        color: var(--vscode-foreground, #0F172A);
        font-size: 12.5px;
        font-weight: 500;
        white-space: nowrap;
        flex-shrink: 0;
        cursor: pointer;
      }
      .mobile-back-btn:hover {
        background: var(--vscode-list-hoverBackground, #F1F5F9);
      }
      @container (max-width: 1039px) {
        .shell,
        .shell.context-open {
          grid-template-columns: 220px minmax(0, 1fr);
        }
        .shell.context-open .pane-context {
          position: absolute;
          top: 0;
          right: 0;
          bottom: 0;
          width: min(300px, 85%);
          z-index: 20;
          box-shadow: -8px 0 24px rgba(15, 23, 42, 0.14);
        }
      }
      @container (max-width: 780px) {
        .shell,
        .shell.context-open {
          grid-template-columns: minmax(0, 1fr);
          overflow-x: hidden;
        }
        .shell .pane-catalogue {
          display: flex;
          border-right: none;
          min-width: 0;
        }
        .shell .pane-document {
          display: none;
          min-width: 0;
          max-width: 100%;
          overflow-x: hidden;
        }
        .shell.detail-open .pane-catalogue {
          display: none;
        }
        .shell.detail-open .pane-document {
          display: flex;
        }
        .shell .mobile-back-btn {
          display: inline-flex;
        }
        .shell .doc-toolbar {
          padding: 0 8px;
          gap: 6px;
          min-width: 0;
          max-width: 100%;
        }
        .shell .doc-path {
          flex: 1 1 0;
          min-width: 0;
        }
        .shell .doc-measure {
          min-width: 0;
          max-width: 100%;
          overflow-x: hidden;
        }
        .shell .draft-toolbar-row {
          padding: 8px 12px 0;
          justify-content: space-between;
          align-items: center;
          gap: 8px;
        }
        .shell .draft-review-wrap {
          padding: 12px 12px 10px;
        }
        .shell .draft-diff {
          padding: 0 12px 16px;
        }
        .shell .connections-section {
          margin: 12px 12px 20px;
        }
        .shell .raw-wrap {
          padding: 10px;
        }
        .shell.context-open .pane-context {
          position: absolute;
          top: 0;
          right: 0;
          bottom: 0;
          width: min(320px, 92%);
          z-index: 25;
          box-shadow: -8px 0 24px rgba(15, 23, 42, 0.18);
        }
      }
      .shell.compact-mobile,
      .shell.compact-mobile.context-open {
        grid-template-columns: minmax(0, 1fr);
        overflow-x: hidden;
      }
      .shell.compact-mobile .pane-catalogue {
        display: flex;
        border-right: none;
        min-width: 0;
      }
      .shell.compact-mobile .pane-document {
        display: none;
        min-width: 0;
        max-width: 100%;
        overflow-x: hidden;
      }
      .shell.compact-mobile.detail-open .pane-catalogue {
        display: none;
      }
      .shell.compact-mobile.detail-open .pane-document {
        display: flex;
      }
      .shell.compact-mobile .mobile-back-btn {
        display: inline-flex;
      }
      .shell.compact-mobile .doc-toolbar {
        padding: 0 8px;
        gap: 6px;
        min-width: 0;
        max-width: 100%;
      }
      .shell.compact-mobile .doc-path {
        flex: 1 1 0;
        min-width: 0;
      }
      .shell.compact-mobile .doc-measure {
        min-width: 0;
        max-width: 100%;
        overflow-x: hidden;
      }
      .shell.compact-mobile .draft-toolbar-row {
        padding: 8px 12px 0;
        justify-content: space-between;
        align-items: center;
        gap: 8px;
      }
      .shell.compact-mobile .draft-review-wrap {
        padding: 12px 12px 10px;
      }
      .shell.compact-mobile .draft-diff {
        padding: 0 12px 16px;
      }
      .shell.compact-mobile .connections-section {
        margin: 12px 12px 20px;
      }
      .shell.compact-mobile .raw-wrap {
        padding: 10px;
      }
      .shell.compact-mobile.context-open .pane-context {
        position: absolute;
        top: 0;
        right: 0;
        bottom: 0;
        width: min(320px, 92%);
        z-index: 25;
        box-shadow: -8px 0 24px rgba(15, 23, 42, 0.18);
      }
      .brand-row {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
      }
      .home-btn {
        font-weight: 600;
        padding: 2px 4px;
        border: none;
        text-align: left;
      }
      .search-input {
        width: 100%;
        box-sizing: border-box;
        padding: 6px 8px;
        font: inherit;
        color: var(--vscode-input-foreground, #0F172A);
        background: var(--vscode-input-background, #FFFFFF);
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        border-radius: 4px;
      }
      .section-heading {
        font-size: 0.78em;
        font-weight: 600;
        text-transform: uppercase;
        letter-spacing: 0.04em;
        color: var(--escurel-muted);
        margin: 0 0 6px;
        display: flex;
        align-items: center;
        justify-content: space-between;
      }
      ul.list {
        list-style: none;
        margin: 0;
        padding: 0;
      }
      .skill-group {
        margin-bottom: 2px;
      }
      .skill-row,
      .instance-row,
      .search-hit,
      .edge-link {
        width: 100%;
        text-align: left;
        border: none;
        border-radius: 6px;
        padding: 4px 8px;
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 6px;
        min-width: 0;
        box-sizing: border-box;
      }
      .skill-row {
        min-height: 28px;
        font-weight: 540;
      }
      .skill-label {
        display: flex;
        align-items: center;
        gap: 6px;
        min-width: 0;
        flex: 1;
      }
      .skill-chevron {
        width: 10px;
        flex-shrink: 0;
        color: var(--escurel-muted);
        text-align: center;
      }
      .row-ellipsis {
        display: block;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
        min-width: 0;
      }
      .instance-row {
        min-height: 28px;
        font-size: 0.92em;
        color: var(--vscode-foreground, #0F172A);
      }
      .instance-row .row-ellipsis {
        width: 100%;
      }
      .loading-row {
        padding: 4px 8px;
        font-size: 0.9em;
      }
      .draft-item {
        width: 100%;
        text-align: left;
        border: 1px solid var(--escurel-border);
        border-radius: 7px;
        padding: 8px 10px;
        display: flex;
        flex-direction: column;
        align-items: stretch;
        gap: 4px;
        background: var(--vscode-editor-background, #FFFFFF);
        min-width: 0;
        box-sizing: border-box;
      }
      .draft-item-meta {
        display: flex;
        align-items: center;
        gap: 6px;
        min-width: 0;
      }
      .draft-item-title {
        display: -webkit-box;
        -webkit-line-clamp: 2;
        -webkit-box-orient: vertical;
        overflow: hidden;
        line-height: 1.32;
        font-weight: 600;
        font-size: 0.92em;
        text-wrap: balance;
      }
      .skill-row:hover,
      .instance-row:hover,
      .draft-item:hover,
      .search-hit:hover,
      .edge-link:hover {
        background: var(--vscode-list-hoverBackground, #F1F5F9);
      }
      .active {
        background: color-mix(in srgb, var(--vscode-textLink-foreground, #0B4F4A) 14%, transparent);
        color: var(--vscode-textLink-foreground, #0B4F4A);
        font-weight: 600;
      }
      .draft-item.active {
        border-color: color-mix(in srgb, var(--vscode-textLink-foreground, #0B4F4A) 42%, transparent);
      }
      .instance-list {
        margin: 2px 0 6px 12px;
        padding-left: 10px;
        border-left: 1px solid var(--escurel-border);
        display: flex;
        flex-direction: column;
        gap: 1px;
      }
      .search-hit {
        flex-direction: column;
        align-items: flex-start;
        gap: 2px;
        margin-bottom: 4px;
        max-width: 100%;
        width: 100%;
        box-sizing: border-box;
        overflow-wrap: anywhere;
        word-break: break-word;
        text-align: left;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-editor-background, #FFFFFF);
      }
      .hit-title {
        font-weight: 600;
        overflow-wrap: anywhere;
      }
      .hit-snippet {
        font-size: 0.85em;
        color: var(--escurel-muted);
        overflow-wrap: anywhere;
      }
      .count-badge {
        flex-shrink: 0;
        font-variant-numeric: tabular-nums;
        font-size: 0.8em;
        padding: 0 6px;
        border-radius: 999px;
        background: var(--vscode-badge-background, #E2E8F0);
        color: var(--vscode-badge-foreground, #0F172A);
      }
      .doc-toolbar {
        display: flex;
        align-items: center;
        justify-content: space-between;
        flex-wrap: nowrap;
        gap: 8px;
        height: 38px;
        min-height: 38px;
        padding: 0 14px;
        border-bottom: 1px solid var(--escurel-border);
        background: var(--vscode-editor-background, #FFFFFF);
        box-sizing: border-box;
        flex-shrink: 0;
      }
      .doc-path {
        flex: 1 1 120px;
        min-width: 120px;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
        font-size: 12.5px;
      }
      .toolbar-actions {
        display: flex;
        align-items: center;
        gap: 6px;
        flex-shrink: 0;
      }
      .toolbar-actions button {
        white-space: nowrap;
        flex-shrink: 0;
      }
      .save-raw {
        height: 26px;
        padding: 0 10px;
        border-radius: 6px;
        font-size: 12px;
        font-weight: 600;
        display: inline-flex;
        align-items: center;
        gap: 5px;
      }
      .unsaved-dot {
        width: 6px;
        height: 6px;
        border-radius: 50%;
        background: var(--vscode-editorWarning-foreground, #F59E0B);
        flex-shrink: 0;
      }
      .system-skills {
        margin-top: 8px;
        border-top: 1px solid var(--escurel-border);
        padding-top: 6px;
      }
      .system-skills > summary {
        cursor: pointer;
        font-size: 0.82em;
        color: var(--escurel-muted);
        padding: 3px 4px;
        user-select: none;
      }
      .item-stack {
        display: flex;
        flex-direction: column;
        align-items: flex-start;
        min-width: 0;
        gap: 1px;
      }
      .item-title {
        display: block;
        max-width: 100%;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
        font-weight: 500;
      }
      .edge-link .item-title {
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
        display: block;
        max-width: 100%;
      }
      .item-sub {
        font-size: 0.76em;
        color: var(--escurel-muted);
        max-width: 100%;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }
      .draft-review-wrap {
        padding: 16px 20px 12px;
      }
      .draft-toolbar-row {
        display: flex;
        justify-content: flex-end;
        padding: 8px 20px 0;
      }
      .draft-toolbar-row .context-toggle {
        margin-left: auto;
      }
      .raw-draft-details > summary {
        cursor: pointer;
        font-size: 0.82em;
        font-weight: 600;
        text-transform: uppercase;
        letter-spacing: 0.04em;
        color: var(--escurel-muted);
        margin-bottom: 6px;
      }
      .raw-wrap {
        padding: 16px;
        display: flex;
        flex-direction: column;
        gap: 10px;
        flex: 1;
      }
      .raw-editor {
        width: 100%;
        min-height: 360px;
        flex: 1;
        box-sizing: border-box;
        font-family: var(--vscode-editor-font-family, ui-monospace, SFMono-Regular, monospace);
        font-size: 0.95em;
        color: var(--vscode-input-foreground, #0F172A);
        background: var(--vscode-input-background, #FFFFFF);
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        border-radius: 4px;
        padding: 10px;
      }
      .banner {
        margin: 8px 16px 0;
        padding: 6px 10px;
        border-radius: 4px;
        font-size: 0.9em;
        border: 1px solid var(--escurel-border);
      }
      .banner.error {
        border-color: var(--vscode-errorForeground, #B91C1C);
        color: var(--vscode-errorForeground, #B91C1C);
      }
      .draft-diff {
        padding: 0 20px 20px;
      }
      .draft-diff pre {
        margin: 0;
        padding: 10px;
        border-radius: 4px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-textCodeBlock-background, #F8FAFC);
        overflow: auto;
        white-space: pre-wrap;
      }
      .loading-note {
        padding: 16px;
      }
      .confirm-wrap {
        padding: 8px 16px;
      }
      .page-draft-banner {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        margin: 8px 16px 0;
        padding: 7px 12px;
        border-radius: 7px;
        border: 1px solid color-mix(in srgb, var(--vscode-editorWarning-foreground, #b45309) 45%, transparent);
        background: color-mix(in srgb, var(--vscode-editorWarning-foreground, #b45309) 14%, var(--vscode-editor-background, #ffffff));
        color: var(--vscode-editorWarning-foreground, #92400e);
        font-size: 0.88em;
      }
      .page-draft-banner button {
        border: 1px solid color-mix(in srgb, var(--vscode-editorWarning-foreground, #b45309) 55%, transparent);
        background: var(--vscode-editor-background, #ffffff);
        color: var(--vscode-editorWarning-foreground, #92400e);
        font-weight: 600;
        font-size: 0.9em;
        padding: 3px 10px;
        border-radius: 6px;
        cursor: pointer;
      }
      .page-draft-banner button:hover {
        background: color-mix(in srgb, var(--vscode-editorWarning-foreground, #b45309) 22%, var(--vscode-editor-background, #ffffff));
      }
      .connections-section {
        margin: 12px 16px 24px;
        padding: 14px 16px;
        border: 1px solid var(--escurel-border);
        border-radius: 10px;
        background: var(--vscode-sideBar-background, #f8fafc);
        display: flex;
        flex-direction: column;
        gap: 10px;
      }
      .connections-groups {
        display: grid;
        grid-template-columns: repeat(auto-fit, minmax(210px, 1fr));
        gap: 10px;
      }
      .connection-group {
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        background: var(--vscode-editor-background, #ffffff);
        padding: 8px 10px;
        display: flex;
        flex-direction: column;
        gap: 6px;
      }
      .connection-group-head {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 6px;
        font-size: 0.8em;
        font-weight: 700;
        text-transform: uppercase;
        letter-spacing: 0.03em;
        color: var(--escurel-muted);
      }
      .connection-link {
        width: 100%;
        text-align: left;
        border: none;
        border-radius: 6px;
        padding: 4px 6px;
        background: transparent;
        color: var(--vscode-foreground, #0f172a);
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 6px;
        font-size: 0.88em;
        cursor: pointer;
      }
      .connection-link:hover {
        background: var(--vscode-list-hoverBackground, #f1f5f9);
      }
      .connection-dir {
        font-size: 0.74em;
        color: var(--escurel-muted);
        flex-shrink: 0;
      }

      /* ── Material Design 3 mobile rules (48×48dp targets, 8dp gaps, rem scaling) ── */
      :host([compact-mobile]) {
        font-size: 1rem;
      }
      .shell.compact-mobile button,
      .shell.compact-mobile summary,
      .shell.compact-mobile .home-btn,
      .shell.compact-mobile .mobile-back-btn,
      .shell.compact-mobile .connection-link {
        min-height: 48px;
        min-width: 48px;
        font-size: 0.875rem;
      }
      .shell.compact-mobile .search input,
      .shell.compact-mobile input[type='search'],
      .shell.compact-mobile input[type='text'] {
        min-height: 48px;
        font-size: 1rem;
        padding: 10px 12px;
        border-radius: 12px;
      }
      .shell.compact-mobile .pane-catalogue {
        font-size: 1rem;
      }
      .shell.compact-mobile .brand-row,
      .shell.compact-mobile .doc-toolbar,
      .shell.compact-mobile .toolbar-actions {
        gap: 8px;
      }
      .shell.compact-mobile .pane-catalogue ul {
        display: flex;
        flex-direction: column;
        gap: 8px;
      }
      .shell.compact-mobile .pane-catalogue .home-btn {
        font-family: var(--font-display, Georgia, serif);
        font-size: 1.25rem;
      }
      .shell.compact-mobile .search-input,
      .shell.compact-mobile .search-hit {
        min-height: 48px;
        font-size: 1rem;
      }
      .shell.compact-mobile .pane-catalogue .chip,
      .shell.compact-mobile .pane-catalogue .section-heading span {
        font-size: 0.75rem;
      }
      .shell.compact-mobile .cat-label,
      .shell.compact-mobile .section-head,
      .shell.compact-mobile .group-head,
      .shell.compact-mobile .chip,
      .shell.compact-mobile .count,
      .shell.compact-mobile .connection-dir {
        font-size: 0.75rem;
      }
      .shell.compact-mobile .row,
      .shell.compact-mobile .group-toggle,
      .shell.compact-mobile .skill-row,
      .shell.compact-mobile .instance-row,
      .shell.compact-mobile .tree-item {
        min-height: 48px;
        padding-top: 10px;
        padding-bottom: 10px;
        font-size: 1rem;
      }
      /* Hide desktop-only raw Markdown & ID-copy actions on phones */
      .shell.compact-mobile .doc-segmented,
      .shell.compact-mobile button.toggle-raw,
      .shell.compact-mobile button[data-action='copy-page-id'] {
        display: none;
      }
    `]}connectedCallback(){super.connectedCallback(),window.addEventListener("keydown",this.onWindowKeydown),this.updateViewportWidth(this.clientWidth),typeof ResizeObserver<"u"&&(this.resizeObserver=new ResizeObserver(e=>{let t=e[0]?.contentRect?.width??this.clientWidth;this.updateViewportWidth(t),this.scheduleVizRefreshIfChanged(t)}),this.resizeObserver.observe(this)),typeof MutationObserver<"u"&&(this.themeObserver=new MutationObserver(()=>{this.scheduleVizRefreshIfChanged()}),this.themeObserver.observe(this,{attributes:!0,attributeFilter:["data-theme"]}),typeof document<"u"&&document.documentElement&&this.themeObserver.observe(document.documentElement,{attributes:!0,attributeFilter:["data-theme"]})),typeof window<"u"&&typeof window.matchMedia=="function"&&(this.colorSchemeMedia=window.matchMedia("(prefers-color-scheme: dark)"),this.colorSchemeMedia.addEventListener?.("change",this.onColorSchemeChange))}disconnectedCallback(){window.removeEventListener("keydown",this.onWindowKeydown),this.resizeObserver?.disconnect(),this.resizeObserver=void 0,this.themeObserver?.disconnect(),this.themeObserver=void 0,this.colorSchemeMedia?.removeEventListener?.("change",this.onColorSchemeChange),this.colorSchemeMedia=void 0,this.vizReloadTimer!==void 0&&(window.clearTimeout(this.vizReloadTimer),this.vizReloadTimer=void 0),super.disconnectedCallback()}currentVizOptions(e){let t=e??this.clientWidth,n=kn(this),s=yi(t,this.compactMobile);return{renderViz:!0,vizTheme:n,vizWidth:s}}vizKey(e){return`${e.vizTheme??""}|${e.vizWidth??""}`}scheduleVizRefreshIfChanged(e){if(this.activeView.kind!=="page"||!this.activePage||!ft(this.activePage.body))return;let t=this.currentVizOptions(e),n=this.vizKey(t),s=this.inFlightVizKey??(this.lastVizTheme!==void 0||this.lastVizWidth!==void 0?`${this.lastVizTheme??""}|${this.lastVizWidth??""}`:void 0);n!==s&&(this.vizReloadTimer!==void 0&&window.clearTimeout(this.vizReloadTimer),this.vizReloadTimer=window.setTimeout(()=>{this.vizReloadTimer=void 0,this.reloadActivePageViz()},250))}async reloadActivePageViz(){let e=this.transport,t=this.activeView;if(!e||t.kind!=="page"||!this.activePage||!ft(this.activePage.body)||this.hasUnsavedRaw||this.saving||this.deciding)return;let n=this.currentVizOptions(),s=this.vizKey(n),a=this.inFlightVizKey??(this.lastVizTheme!==void 0||this.lastVizWidth!==void 0?`${this.lastVizTheme??""}|${this.lastVizWidth??""}`:void 0);if(s===a)return;this.inFlightVizKey=s;let l=this.loadGeneration,d=++this.vizRequestGeneration,p=await e.expand(t.pageId,!0,!0,n).catch(()=>{});d===this.vizRequestGeneration&&(this.inFlightVizKey=void 0),!(!p||l!==this.loadGeneration||d!==this.vizRequestGeneration||this.hasUnsavedRaw||this.saving)&&(this.lastVizTheme=n.vizTheme,this.lastVizWidth=n.vizWidth,this.showPage(p,t.pageId))}readRailPref(){try{let e=window.localStorage?.getItem(Zn);if(e==="true")return!0;if(e==="false")return!1}catch{}}writeRailPref(e){try{window.localStorage?.setItem(Zn,String(e))}catch{}}updateViewportWidth(e){if(e<=0)return;let t=e>=pl;t!==this.isWideViewport&&(this.isWideViewport=t,this.syncRailForView(this.activeView))}syncRailForView(e){this.isWideViewport&&!this.compactMobile?e.kind==="page"||e.kind==="skill"?this.contextOpen=this.readRailPref()??!0:this.contextOpen=!1:this.contextOpen=!1}toggleContextRail(){let e=!this.contextOpen;this.contextOpen=e,this.isWideViewport&&!this.compactMobile&&(this.activeView.kind==="page"||this.activeView.kind==="skill")&&this.writeRailPref(e)}closeContextRail(){this.contextOpen=!1,this.isWideViewport&&!this.compactMobile&&(this.activeView.kind==="page"||this.activeView.kind==="skill")&&this.writeRailPref(!1)}backToCatalogue(){this.mobileDetailOpen=!1,this.contextOpen=!1,this.closeOverflowMenus()}renderMobileBackButton(){return o`<button
      type="button"
      class="mobile-back-btn"
      data-action="mobile-back"
      aria-label="Back to list"
      @click=${()=>this.backToCatalogue()}
    >← Back</button>`}closeOverflowMenus(){for(let e of Array.from(this.renderRoot.querySelectorAll("details.doc-overflow[open]")))e.open=!1}onShellClick(e){let t=e.composedPath();t.some(s=>s instanceof HTMLElement&&s.classList?.contains("doc-overflow"))||this.closeOverflowMenus(),(!this.isWideViewport||this.compactMobile)&&this.contextOpen&&(t.some(a=>a instanceof HTMLElement&&(a.classList?.contains("pane-context")||a.dataset?.action==="toggle-context"))||(this.contextOpen=!1))}get hasUnsavedRaw(){return this.rawMode&&this.rawContent!==this.rawBaseline}navigate(e){return this.activeView=e,this.mobileDetailOpen=e.kind!=="home",this.confirmDeletePageId=void 0,this.rawMode=!1,this.rawContent="",this.rawBaseline="",this.activePage=void 0,this.activePageModel=void 0,this.neighbours=void 0,this.recentRuns=[],this.activeDraft=void 0,this.activeDraftDiff=void 0,this.diffError="",this.confirmDiscard=!1,this.errorMessage="",this.statusMessage="",this.vizReloadTimer!==void 0&&(window.clearTimeout(this.vizReloadTimer),this.vizReloadTimer=void 0),this.inFlightVizKey=void 0,this.lastVizTheme=void 0,this.lastVizWidth=void 0,this.vizRequestGeneration+=1,this.syncRailForView(e),++this.loadGeneration}reportError(e){this.errorMessage=e}showPage(e,t){let n=e.page?.skill??t.split("/")[1]??"",s=this.skills.find(a=>a.id===n)??es(n);this.activePage=e,this.activePageModel=Vr(e,s),this.rawContent=e.content??e.body??"",this.rawBaseline=this.rawContent}async refreshLive(){if(!this.transport||this.hasUnsavedRaw||this.saving||this.deciding||(await this.bootstrap({preserveView:!0}),!this.transport||this.hasUnsavedRaw||this.saving||this.deciding))return;let e=this.activeView;if(e.kind!=="page"||!this.activePage)return;let t=this.loadGeneration,n=++this.vizRequestGeneration,s=this.currentVizOptions();this.inFlightVizKey=this.vizKey(s);let a=await this.transport.expand(e.pageId,!0,!0,s).catch(()=>{});if(n===this.vizRequestGeneration&&(this.inFlightVizKey=void 0),!(!a||t!==this.loadGeneration||n!==this.vizRequestGeneration||this.hasUnsavedRaw||this.saving||this.deciding))if(this.lastVizTheme=s.vizTheme,this.lastVizWidth=s.vizWidth,a.content_sha256!==this.activePage?.content_sha256)this.showPage(a,e.pageId);else{let l=a.page?.skill??e.pageId.split("/")[1]??"",d=this.skills.find(p=>p.id===l)??es(l);this.activePage=a,this.activePageModel=Vr(a,d)}}updated(e){e.has("compactMobile")&&(this.compactMobile||e.get("compactMobile")===!0)&&(this.syncRailForView(this.activeView),this.scheduleVizRefreshIfChanged()),e.has("transport")&&this.transport&&this.transport!==this.lastTransport&&(this.lastTransport=this.transport,this.bootstrap()),e.has("rawMode")&&this.rawMode&&!customElements.get("escurel-markdown-editor")&&Et().then(t=>{t&&this.rawMode&&this.requestUpdate()})}emitCountsChanged(){this.dispatchEvent(new CustomEvent("escurel-counts-changed",{detail:{drafts:this.drafts.length},bubbles:!0,composed:!0}))}async bootstrap(e={}){let t=this.transport;if(!t)return;let n=++this.bootstrapGeneration;e.preserveView||(this.errorMessage="");try{let[s,a,l]=await Promise.all([t.listTools().catch(()=>[]),t.listSkills(),t.listRuntimes?t.listRuntimes().catch(()=>({runtimes:[]})):Promise.resolve({runtimes:[]})]);if(n!==this.bootstrapGeneration)return;this.skills=a,this.runtimes=l.runtimes??[],this.canListDrafts=s.includes("list_drafts"),this.canDeletePage=s.length===0||s.includes("delete_page");let d=new Set,p=this.compactMobile?[]:a.filter(m=>!this.isDataFeedSkill(m)),h=!1,[u,f]=await Promise.all([Promise.all(p.map(async m=>{try{let x=await t.listInstances(m.id);return[m.id,x.instances]}catch{return d.add(m.id),[m.id,[]]}})),this.canListDrafts?t.listDrafts().catch(()=>(h=!0,[])):Promise.resolve([])]);if(n!==this.bootstrapGeneration)return;this.instancesBySkill={...this.instancesBySkill,...Object.fromEntries(u)},this.loadedSkills={...this.loadedSkills,...Object.fromEntries(p.map(m=>[m.id,!0]))},this.failedSkills=d,this.drafts=f,this.draftsFailed=h,this.canListDrafts&&!h&&this.emitCountsChanged(),this.loaded=!0,e.preserveView||(this.initialPageId?await this.openPage(this.initialPageId):this.initialSkillId?this.openSkill(this.initialSkillId):this.initialDraftId&&await this.openDraft(this.initialDraftId))}catch(s){this.errorMessage=s instanceof Error?s.message:String(s)}}isDataFeedSkill(e){return!Me(e.id)&&e.role==="helper"&&e.backend?.kind==="sql_view"}get userSkills(){return this.skills.filter(e=>!Me(e.id)&&!this.isDataFeedSkill(e)).sort((e,t)=>{let n=e.role==="report"?0:1,s=t.role==="report"?0:1;return n-s})}get dataFeedSkills(){return this.skills.filter(e=>this.isDataFeedSkill(e))}get systemSkills(){return this.skills.filter(e=>Me(e.id))}instanceLabel(e,t){let n=e.frontmatter??{};if(typeof n.title=="string"&&n.title.trim())return n.title.trim();if(typeof n.name=="string"&&n.name.trim())return n.name.trim();let s=q(e.page_id,t);return typeof n.description=="string"&&n.description.trim()?`${s} \xB7 ${n.description.trim()}`:s||(e.page_id.split("/").pop()?.replace(/\.md$/i,"")??e.page_id)}async ensureSkillInstances(e){let t=this.transport;if(!(!t||this.loadedSkills[e]||this.loadingSkills[e])){this.loadingSkills={...this.loadingSkills,[e]:!0};try{let n=await t.listInstances(e);if(this.instancesBySkill={...this.instancesBySkill,[e]:n.instances},this.loadedSkills={...this.loadedSkills,[e]:!0},this.failedSkills.has(e)){let s=new Set(this.failedSkills);s.delete(e),this.failedSkills=s}}catch{let n=new Set(this.failedSkills);n.add(e),this.failedSkills=n}finally{let{[e]:n,...s}=this.loadingSkills;this.loadingSkills=s}}}resolvePageTitle(e,t){if(t&&t.trim()&&t.trim()!==e)return t.trim();for(let s of Object.values(this.instancesBySkill)){let a=s.find(l=>l.page_id===e);if(a){let l=a.frontmatter?.title??a.frontmatter?.name;if(typeof l=="string"&&l.trim())return l.trim()}}return(e.split("/").pop()??e).replace(/\.md$/i,"")}findInstance(e,t){let n=t&&this.instancesBySkill[t]?[this.instancesBySkill[t]]:Object.values(this.instancesBySkill);for(let s of n){let a=s.find(l=>l.page_id===e||t&&q(l.page_id,t)===e);if(a)return a}}edgeTitle(e){return this.resolvePageTitle(this.findInstance(e.page_id,e.skill)?.page_id??e.page_id,e.title)}async openEdge(e){(!this.isWideViewport||this.compactMobile)&&(this.contextOpen=!1),e.skill&&!e.page_id.includes("/")?await this.openWikilink(`[[${e.skill}::${e.page_id}]]`):await this.openPage(e.page_id)}isNewPageDraft(e){return!e.base_sha256&&!this.findInstance(e.target_page_id)}onSearchInput(e){let t=e.target.value;this.searchQuery=t;let n=++this.searchGeneration;this.searchDebounceTimer!==void 0&&(window.clearTimeout(this.searchDebounceTimer),this.searchDebounceTimer=void 0);let s=t.trim();if(!s||!this.transport){this.searchHits=[],this.searching=!1;return}this.searching=!0;let a=this.transport,l=async()=>{try{let d=await a.search(s);n===this.searchGeneration&&(this.searchHits=d.hits)}catch(d){n===this.searchGeneration&&(this.errorMessage=oe(d))}finally{n===this.searchGeneration&&(this.searching=!1)}};this.searchDebounceTimer=window.setTimeout(()=>{this.searchDebounceTimer=void 0,l()},220)}async refreshRecentRunsForPage(e,t=this.loadGeneration){let n=this.transport;if(!n?.listEvents)return;let s=await n.listEvents({instance_page_id:e,label_skill:"escurel:run",include_system:!0,newest_first:!0,limit:20}).catch(()=>({events:[]}));t===this.loadGeneration&&(this.recentRuns=Ge(s.events??[]))}async openPage(e){let t=this.transport;if(!t||this.loadingPage&&this.inFlightPageId===e)return;this.inFlightPageId=e;let n=this.navigate({kind:"page",pageId:e}),s=this.vizRequestGeneration,a=this.currentVizOptions();this.lastVizTheme=a.vizTheme,this.lastVizWidth=a.vizWidth,this.loadingPage=!0;try{let[l,d,p]=await Promise.all([t.expand(e,!0,!0,a),t.neighbours(e,"both").catch(()=>({page_id:e,inbound:[],outbound:[]})),t.listEvents?t.listEvents({instance_page_id:e,label_skill:"escurel:run",include_system:!0,newest_first:!0,limit:20}).catch(()=>({events:[]})):Promise.resolve({events:[]})]);if(n!==this.loadGeneration||s!==this.vizRequestGeneration)return;this.neighbours=d,this.recentRuns=Ge(p.events??[]),this.showPage(l,e)}catch(l){n===this.loadGeneration&&(this.errorMessage=oe(l))}finally{n===this.loadGeneration&&(this.loadingPage=!1,this.inFlightPageId="")}}openSkill(e){this.navigate({kind:"skill",skillId:e})}async openDraft(e){let t=this.transport;if(!t)return;let n=this.navigate({kind:"draft",draftId:e}),s="";try{let[a,l]=await Promise.all([t.getDraft(e),t.diffDraft?t.diffDraft(e).catch(d=>{s=oe(d)}):Promise.resolve(void 0)]);if(n!==this.loadGeneration)return;this.activeDraft=a,this.activeDraftDiff=l,this.diffError=s}catch(a){n===this.loadGeneration&&(this.errorMessage=oe(a))}}async openWikilink(e){let t=this.transport;if(!t||this.loadingLink)return;let n=this.loadGeneration;this.loadingLink=!0;try{let s=await t.resolve(e);if(n!==this.loadGeneration)return;s.exists&&s.page?.page_id?await this.openPage(s.page.page_id):this.errorMessage=`Unresolved wikilink: ${e}`}catch(s){this.errorMessage=s instanceof Error?s.message:String(s)}finally{this.loadingLink=!1}}async saveRaw(){let e=this.transport,t=this.activePage;if(!e||!t?.page?.page_id)return;let n=this.loadGeneration;this.saving=!0,this.vizRequestGeneration+=1,this.inFlightVizKey=void 0,this.errorMessage="",this.statusMessage="";try{let s=this.skills.find(l=>l.id===t.page?.skill),a=await e.updatePage(t.page.page_id,this.rawContent,t.content_sha256??"",s?.autonomy);if(n!==this.loadGeneration)return;if(a.held_for_review)this.rawBaseline=this.rawContent,this.statusMessage="Change held for review as a pending draft.";else{let l=++this.vizRequestGeneration,d=this.currentVizOptions();this.inFlightVizKey=this.vizKey(d);let p=await e.expand(t.page.page_id,!0,!0,d);if(l===this.vizRequestGeneration&&(this.inFlightVizKey=void 0),n!==this.loadGeneration||l!==this.vizRequestGeneration)return;this.lastVizTheme=d.vizTheme,this.lastVizWidth=d.vizWidth,this.showPage(p,t.page.page_id),this.statusMessage=`Saved${a.new_version?` (${a.new_version})`:""}.`}}catch(s){this.inFlightVizKey=void 0,n===this.loadGeneration&&(this.errorMessage=oe(s))}finally{this.saving=!1}}async decideDraft(e,t,n){if(!this.transport||this.deciding)return;let s=this.loadGeneration,a=Xr(e);this.deciding=!0,this.decidingAction=t,this.confirmDiscard=!1,this.errorMessage="";try{let l=t==="approve"?await this.transport.promoteDraft(e.draft_id,n?{content:n}:void 0):await this.transport.discardDraft(e.draft_id);if(l?.ok===!1)throw new Error(or(l,`The draft could not be ${t==="approve"?"approved":"rejected"}.`));this.drafts=this.drafts.filter(d=>d.draft_id!==e.draft_id),this.emitCountsChanged(),s===this.loadGeneration&&this.navigate({kind:"home"}),this.statusMessage=`${t==="approve"?"Approved":"Rejected"}: ${a}`,await this.bootstrap({preserveView:!0})}catch(l){this.errorMessage=oe(l)}finally{this.deciding=!1,this.decidingAction=void 0}}toggleSkillExpanded(e){let t=!this.expandedSkills[e];this.expandedSkills={...this.expandedSkills,[e]:t},t&&this.ensureSkillInstances(e)}buildOverview(){let e=this.userSkills,t=[{id:"open",title:"Skills",tone:"neutral",headline:`${e.length} skill${e.length===1?"":"s"}`,empty:"No skills loaded yet.",items:e.slice(0,6).map(n=>({key:`skill:${n.id}`,label:n.title??n.id,detail:n.summary??n.description,tone:"neutral"}))}];return this.canListDrafts&&t.push({id:"decisions",title:"Pending Drafts",tone:this.drafts.length||this.draftsFailed?"attention":"ok",headline:this.draftsFailed?"Could not load drafts":this.drafts.length?`${this.drafts.length} waiting for review`:"All caught up",empty:this.draftsFailed?"Refresh to try again.":"No drafts waiting for review.",items:this.drafts.map(n=>({key:`draft:${n.draft_id}`,label:Xr(n),detail:`${this.isNewPageDraft(n)?"New page":"Update"} \xB7 ${n.reason??n.target_page_id}`,tone:"attention"}))}),{updatedAt:new Date().toISOString(),focusOn:!1,tiles:t}}focusRailForSkill(e,t="run"){this.contextOpen=!0,this.updateComplete.then(()=>{this.renderRoot.querySelector("escurel-run-rail")?.prefillSkill(e,t)})}async copyPageId(e){this.closeOverflowMenus();try{await navigator.clipboard?.writeText(e)}catch{}this.statusMessage=`Copied page ID: ${e}`}get pageCapabilities(){return["show-raw","open-wikilink","open-page","view-skill","start-skill","refresh",...this.hostCapabilities]}askHost(e,t){ye(this.hostCapabilities,e)&&this.dispatchEvent(new CustomEvent(`escurel-${e}`,{detail:t,bubbles:!0,composed:!0}))}onPageMessage(e){let t=e.detail;if(t.type==="show-runs"){let n=this.activePage?.page?.page_id;n&&this.askHost("show-runs",{pageId:n})}else if(t.type==="open-run")this.askHost("open-run",{runId:t.runId});else if(t.type==="open-thread")this.askHost("open-thread",{rootEventId:t.rootEventId});else if(t.type==="refresh")this.activeView.kind==="page"&&this.openPage(this.activeView.pageId);else if(t.type==="show-raw")this.rawMode=!0;else if(t.type==="open-wikilink")this.openWikilink(t.wikilink);else if(t.type==="open-page"||t.pageId){let n=t.pageId;n&&this.openPage(n)}else if(t.type==="view-skill"){let n=t.skill||this.activePage?.page?.skill;n&&this.openSkill(n)}else if(t.type==="start-skill"){let n=t.mode==="plan"?"plan":"run";this.focusRailForSkill(t.skill,n)}}onOverviewMessage(e){let t=e.detail;t.type==="refresh"?this.bootstrap():t.type==="open"&&t.key&&(t.key.startsWith("skill:")?this.openSkill(t.key.slice(6)):t.key.startsWith("draft:")?this.openDraft(t.key.slice(6)):t.key.startsWith("page:")&&this.openPage(t.key.slice(5)))}renderSkillItem(e){let t=this.instancesBySkill[e.id]??[],n=!!this.expandedSkills[e.id],s=this.activeView.kind==="skill"&&this.activeView.skillId===e.id,a=!!this.loadedSkills[e.id],l=!!this.loadingSkills[e.id],d=this.failedSkills.has(e.id)?"\u2014":l?"\u2026":a?String(t.length):this.isDataFeedSkill(e)?"feed":"\u203A",p=e.title??e.id;return o`
      <li class="skill-group">
        <button
          class=${`skill-row ${s?"active":""}`}
          title=${p}
          aria-expanded=${n?"true":"false"}
          @click=${()=>{this.toggleSkillExpanded(e.id),this.openSkill(e.id)}}
        >
          <span class="skill-label">
            <span class="skill-chevron" aria-hidden="true">${n?"\u25BE":"\u25B8"}</span>
            <span class="row-ellipsis">${p}</span>
          </span>
          <span class="count-badge">${d}</span>
        </button>
        ${n?o`
              <ul class="list instance-list">
                ${l&&!t.length?o`<li class="loading-row" style="list-style:none;">
                      <escurel-loading-state
                        variant="inline"
                        label="Loading notes…"
                        .active=${!0}
                        @escurel-retry=${()=>void this.ensureSkillInstances(e.id)}
                      ></escurel-loading-state>
                    </li>`:t.map(h=>{let u=this.activeView.kind==="page"&&this.activeView.pageId===h.page_id,f=this.instanceLabel(h,e.id);return o`
                        <li>
                          <button
                            class=${`instance-row ${u?"active":""}`}
                            title=${f}
                            @click=${()=>void this.openPage(h.page_id)}
                          >
                            <span class="row-ellipsis">${f}</span>
                          </button>
                        </li>
                      `})}
              </ul>
            `:c}
      </li>
    `}renderDraftsSection(e=!1){return!this.showDraftsInSidebar||!this.canListDrafts?c:o`
      <section class=${`drafts-section${e?" is-urgent":""}`}>
        <div class="section-heading">
          <span>Pending Drafts</span>
          <span class="count-badge">${this.draftsFailed?"\u2014":this.drafts.length}</span>
        </div>
        ${this.drafts.length?o`
              <ul class="list">
                ${this.drafts.map(t=>{let n=this.activeView.kind==="draft"&&this.activeView.draftId===t.draft_id,s=t.author==="anonymous"?"Local agent":t.author,a=Xr(t),l=Pe(t.created_at),d=de(t.created_at);return o`
                    <li>
                      <button
                        class=${`draft-item ${n?"active":""}`}
                        title=${`${a}
${t.target_page_id}`}
                        @click=${()=>void this.openDraft(t.draft_id)}
                      >
                        <span class="draft-item-meta">
                          <span class="tag">${this.isNewPageDraft(t)?"New":"Update"}</span>
                          <span class="item-sub" title=${d}
                            >${[s,l].filter(Boolean).join(" \xB7 ")}</span
                          >
                        </span>
                        <span class="draft-item-title">${a}</span>
                      </button>
                    </li>
                  `})}
              </ul>
            `:o`<p class="muted">
              ${this.draftsFailed?"Drafts could not be loaded.":"No pending drafts."}
            </p>`}
      </section>
    `}renderCatalogue(){let e=this.userSkills,t=this.dataFeedSkills,n=this.systemSkills,s=this.activeView.kind==="skill"&&t.some(d=>d.id===this.activeView.skillId),a=this.activeView.kind==="skill"&&Me(this.activeView.skillId),l=this.showDraftsInSidebar&&this.canListDrafts&&this.drafts.length>0;return o`
      <aside class="pane-catalogue" aria-label="Knowledge catalogue">
        ${this.compactMobile?c:o`<div class="brand-row">
              <button
                class="home-btn"
                @click=${()=>{this.navigate({kind:"home"})}}
              >
                Escurel Explorer
              </button>
              <span class="chip">${e.length}</span>
            </div>`}

        <input
          class="search-input"
          type="search"
          placeholder=${this.compactMobile?"Search notes\u2026":"Search knowledge\u2026"}
          aria-label=${this.compactMobile?"Search notes":"Search knowledge"}
          .value=${this.searchQuery}
          @input=${this.onSearchInput}
        />

        ${this.searchQuery.trim()?o`
              <section>
                <div class="section-heading">
                  <span>Search results</span>
                  ${this.searching?o`<escurel-loading-state variant="inline" label="Searching…" .active=${!0}></escurel-loading-state>`:o`<span>${this.searchHits.length}</span>`}
                </div>
                ${this.searching?o`<escurel-loading-state
                      variant="list"
                      label="Searching notes…"
                      .rows=${2}
                      .active=${!0}
                    ></escurel-loading-state>`:this.searchHits.length?this.searchHits.map(d=>{let p=d.frontmatter_excerpt,h=typeof p?.title=="string"&&p.title.trim()?p.title.trim():typeof p?.name=="string"&&p.name.trim()?p.name.trim():"",f=((d.slug??d.page_id??"").replace(/\\/g,"/").split("/").pop()??"").replace(/\.md$/i,"").replace(/[_-]+/g," ").replace(/\s+/g," ").trim(),m=h||(f?f.charAt(0).toUpperCase()+f.slice(1):d.page_id);return o`
                        <button
                          class="search-hit"
                          @click=${()=>void this.openPage(d.page_id)}
                        >
                          <span class="hit-title">${m}</span>
                          <span class="hit-snippet">${d.snippet}</span>
                        </button>
                      `}):o`<p class="muted">${this.compactMobile?"No matching notes.":"No matching pages."}</p>`}
              </section>
            `:c}

        ${l?this.renderDraftsSection(!0):c}

        <section>
          <div class="section-heading"><span>${this.compactMobile?"Collections":"Skills"}</span></div>
          ${!this.loaded&&!this.errorMessage?o`<escurel-loading-state
                variant="list"
                label="Loading notes…"
                .rows=${3}
                .active=${!0}
                @escurel-retry=${()=>void this.bootstrap()}
              ></escurel-loading-state>`:o`<ul class="list">
                ${e.map(d=>this.renderSkillItem(d))}
              </ul>`}
          ${t.length?o`
                <details class="system-skills data-feeds" ?open=${s}>
                  <summary>Data feeds (${t.length})</summary>
                  <ul class="list">
                    ${t.map(d=>this.renderSkillItem(d))}
                  </ul>
                </details>
              `:c}
          ${n.length?o`
                <details class="system-skills" ?open=${a}>
                  <summary>System skills (${n.length})</summary>
                  <ul class="list">
                    ${n.map(d=>this.renderSkillItem(d))}
                  </ul>
                </details>
              `:c}
        </section>

        ${l?c:this.renderDraftsSection(!1)}
      </aside>
    `}renderDocument(){let e=this.activeView,t=o`
      ${this.errorMessage?o`<div class="banner error" role="alert">${this.errorMessage}</div>`:c}
      ${this.statusMessage?o`<div class="banner" role="status">${this.statusMessage}</div>`:c}
    `;if(e.kind==="home")return o`
        <main class="pane-document">
          ${this.deciding?o`<div
                class="escurel-progress-bar"
                role="progressbar"
                aria-label=${this.decidingAction==="discard"?"Rejecting draft\u2026":"Approving draft\u2026"}
              ></div>`:c}
          <div class="doc-measure">
            ${t}
            <escurel-overview
              .view=${this.loaded?this.buildOverview():void 0}
              .hostCapabilities=${["refresh","open"]}
              @escurel-message=${this.onOverviewMessage}
            ></escurel-overview>
          </div>
        </main>
      `;if(e.kind==="skill"){let h=this.skills.find(x=>x.id===e.skillId),u=h?Mn(h,this.instancesBySkill[h.id]??[],[]):void 0,f=`markdown/skills/${e.skillId}.md`,m=this.isPageDeletable(e);return o`
        <main class="pane-document">
          <div class="doc-toolbar">
            ${this.renderMobileBackButton()}
            <span class="muted doc-path" title=${f}>Skills / ${h?.title??e.skillId}</span>
            <div class="toolbar-actions">
              <details class="doc-overflow">
                <summary aria-label="More actions" title="More actions">⋯</summary>
                <div class="doc-overflow-menu" role="menu">
                  <button
                    type="button"
                    role="menuitem"
                    data-action="copy-page-id"
                    @click=${()=>void this.copyPageId(f)}
                  >
                    Copy page ID
                  </button>
                  ${m?o`<button
                        type="button"
                        role="menuitem"
                        class="danger"
                        data-action="delete-page"
                        ?disabled=${this.deleting}
                        @click=${()=>{this.closeOverflowMenus(),this.confirmDeletePageId=this.confirmDeletePageId===f?void 0:f}}
                      >
                        Delete…
                      </button>`:c}
                </div>
              </details>
              <button
                type="button"
                class="context-toggle"
                data-action="toggle-context"
                aria-expanded=${this.contextOpen?"true":"false"}
                aria-label="Toggle run and info rail"
                title="Toggle run & info rail"
                @click=${()=>this.toggleContextRail()}
              >
                ${Yr()}
              </button>
            </div>
          </div>
          ${this.confirmDeletePageId===f?o`<div class="confirm-wrap">
                ${Te({message:`Delete skill "${h?.title||e.skillId}"?`,button:"Delete skill",detail:"Only skills with no remaining records can be deleted."},()=>void this.executeDeletePage(f,h?.title||e.skillId,"skill"),()=>{this.confirmDeletePageId=void 0},{busy:this.deleting,busyLabel:"Deleting\u2026"})}
              </div>`:c}
          <div class="doc-measure">
            ${t}
            <escurel-skill-page
              .model=${u}
              .hostCapabilities=${["open-page","start-skill"]}
              @escurel-message=${x=>{x.detail.type==="open-page"&&x.detail.pageId?this.openPage(x.detail.pageId):x.detail.type==="start-skill"&&x.detail.skill&&this.focusRailForSkill(x.detail.skill,x.detail.mode==="plan"?"plan":"run")}}
            ></escurel-skill-page>
          </div>
        </main>
      `}if(e.kind==="draft"){let h=this.activeDraft,u=h?this.findInstance(h.target_page_id):void 0,f=u?this.resolvePageTitle(u.page_id):void 0,m=h?ze(h,this.activeDraftDiff,f):void 0,x=!!m?.renderedBody,k=!!(m?.truncated&&!(m.isNewPage&&x)),y=h?.author==="anonymous"?"Local agent":h?.author??"";return o`
        <main class="pane-document">
          ${this.deciding?o`<div
                class="escurel-progress-bar"
                role="progressbar"
                aria-label=${this.decidingAction==="discard"?"Rejecting draft\u2026":"Approving draft\u2026"}
              ></div>`:c}
          <div class="doc-measure">
          ${t}
          ${h&&m?o`
                <div class="draft-toolbar-row">
                  ${this.renderMobileBackButton()}
                  <button
                    type="button"
                    class="context-toggle"
                    data-action="toggle-context"
                    aria-expanded=${this.contextOpen?"true":"false"}
                    aria-label="Toggle info rail"
                    title="Toggle info rail"
                    @click=${()=>this.toggleContextRail()}
                  >
                    ${Yr()}
                  </button>
                </div>
                <div class="draft-review-wrap">
                  <escurel-draft-review
                    .draft=${h}
                    .diff=${this.activeDraftDiff}
                    .targetTitle=${f}
                    .diffError=${this.diffError}
                    .compactMobile=${this.compactMobile}
                    .busy=${this.deciding}
                    .busyAction=${this.decidingAction}
                    @draft-approve=${b=>void this.decideDraft(b.detail.draft,"approve",b.detail.editedContent)}
                    @draft-discard=${b=>{this.compactMobile?this.decideDraft(b.detail.draft,"discard"):this.confirmDiscard=!0}}
                  ></escurel-draft-review>
                </div>
                ${this.confirmDiscard?o`<div class="confirm-wrap">
                      ${Te({message:"Reject this draft?",detail:"The proposed change is dropped. The current page stays as it is.",button:"Reject draft"},()=>void this.decideDraft(h,"discard"),()=>{this.confirmDiscard=!1},{busy:this.deciding&&this.decidingAction==="discard",busyLabel:"Rejecting\u2026"})}
                    </div>`:c}
                ${k?o`<div class="banner" role="note">
                      Preview shortened. The full proposed text is below.
                    </div>`:c}
                <div class="draft-diff">
                  <details
                    class="raw-draft-details"
                    ?open=${!this.activeDraftDiff||!m.keyFields.length&&!m.blockChanges.length&&!x||k}
                  >
                    <summary>Raw proposed Markdown &amp; technical details</summary>
                    <escurel-review-preview
                      .view=${{sections:[{id:"draft-summary",title:"Technical summary",blocks:[{type:"facts",rows:[{label:"Target",value:h.target_page_id},{label:"Draft ID",value:h.draft_id},{label:"Author",value:y},{label:"Status",value:h.status},...h.base_sha256?[{label:"Base SHA",value:h.base_sha256.slice(0,16)}]:[],...m.boilerplateFields.length?[{label:"Metadata",value:m.boilerplateFields.map(b=>`${b.key}: ${b.toText??b.fromText??""}`).join(" \xB7 ")}]:[]]}]}],actions:[],forms:[]}}
                    ></escurel-review-preview>
                    <pre>${h.content}</pre>
                  </details>
                </div>
              `:this.errorMessage?c:o`<p class="muted loading-note">Loading draft…</p>`}
          </div>
        </main>
      `}let n=this.loadingPage||this.saving||this.deleting,s=this.saving?"Saving changes\u2026":this.deleting?"Deleting record\u2026":"Loading page\u2026",a=this.activePage?.page?.skill??e.pageId.split("/")[1]??"",l=this.skills.find(h=>h.id===a),d=this.rawMode?"Editing Markdown":`${l?.title??(a||"Record")} / ${je(e.pageId)}`,p=this.isPageDeletable(e);return o`
      <main class="pane-document">
        ${this.loadingLink||n?o`<escurel-loading-state
              variant="bar"
              label=${this.loadingLink?"Opening link\u2026":s}
              .active=${!0}
            ></escurel-loading-state>`:c}
        <div class="doc-toolbar">
          ${this.renderMobileBackButton()}
          <span class="muted doc-path" title=${e.pageId}>${d}</span>
          <div class="toolbar-actions">
            ${this.activePage?o`<div class="doc-segmented" role="group" aria-label="View mode">
                  <button
                    type="button"
                    data-mode="read"
                    aria-pressed=${this.rawMode?"false":"true"}
                    @click=${()=>{this.rawMode=!1}}
                  >
                    Read
                  </button>
                  <button
                    type="button"
                    class="toggle-raw"
                    data-mode="edit"
                    aria-pressed=${this.rawMode?"true":"false"}
                    @click=${()=>{this.rawMode=!0}}
                  >
                    Edit
                  </button>
                </div>`:c}
            ${this.rawMode&&this.activePage?o`
                  <button
                    type="button"
                    class="primary save-raw"
                    data-action="save-raw"
                    ?disabled=${this.saving}
                    title=${this.hasUnsavedRaw?"Save unsaved changes (Cmd/Ctrl+S)":"Save changes"}
                    @click=${()=>void this.saveRaw()}
                  >
                    ${this.saving?o`<span class="escurel-spinner" aria-hidden="true"></span>Saving…`:o`Save${this.hasUnsavedRaw?o`<span class="unsaved-dot" aria-label="Unsaved changes"></span>`:c}`}
                  </button>
                `:c}
            <details class="doc-overflow">
              <summary aria-label="More actions" title="More actions">⋯</summary>
              <div class="doc-overflow-menu" role="menu">
                <button
                  type="button"
                  role="menuitem"
                  data-action="copy-page-id"
                  @click=${()=>void this.copyPageId(e.pageId)}
                >
                  Copy page ID
                </button>
                ${p?o`<button
                      type="button"
                      role="menuitem"
                      class="danger"
                      data-action="delete-page"
                      ?disabled=${this.deleting}
                      @click=${()=>{this.closeOverflowMenus(),this.confirmDeletePageId=this.confirmDeletePageId===e.pageId?void 0:e.pageId}}
                    >
                      Delete…
                    </button>`:c}
              </div>
            </details>
            <button
              type="button"
              class="context-toggle"
              data-action="toggle-context"
              aria-expanded=${this.contextOpen?"true":"false"}
              aria-label="Toggle run and info rail"
              title="Toggle run & info rail"
              @click=${()=>this.toggleContextRail()}
            >
              ${Yr()}
            </button>
          </div>
        </div>
        ${this.confirmDeletePageId===e.pageId?o`<div class="confirm-wrap">
              ${Te({message:`Delete "${this.resolvePageTitle(e.pageId,this.activePageModel?.title)}"?`,button:"Delete",detail:"Removes this record from Explore and search (archived in history)."},()=>void this.executeDeletePage(e.pageId,this.resolvePageTitle(e.pageId,this.activePageModel?.title),"page",this.activePage?.page?.skill),()=>{this.confirmDeletePageId=void 0},{busy:this.deleting,busyLabel:"Deleting\u2026"})}
            </div>`:c}
        ${t}
        ${this.renderPageDraftBanner(e.pageId)}
        ${this.rawMode?o`
              <div class="raw-wrap">
                ${customElements.get("escurel-markdown-editor")?o`<escurel-markdown-editor
                      class="raw-editor-enhanced"
                      .value=${this.rawContent}
                      .skillSchema=${l}
                      .skills=${this.skills}
                      .pages=${this.knownEditorPages()}
                      .renderedViz=${this.activePage?.rendered_viz}
                      .dirty=${this.hasUnsavedRaw}
                      @escurel-change=${h=>{this.rawContent=h.detail.value}}
                      @escurel-save=${()=>void this.saveRaw()}
                    ></escurel-markdown-editor>`:o`<textarea
                      class="raw-editor"
                      aria-label="Raw Markdown editor"
                      .value=${this.rawContent}
                      @input=${h=>{this.rawContent=h.target.value}}
                    ></textarea>`}
              </div>
            `:this.loadingPage&&!this.activePage?o`<p class="muted loading-note"><span class="escurel-spinner" aria-hidden="true"></span>Loading page…</p>`:this.errorMessage&&!this.activePageModel?c:o`
              <div class="doc-measure">
                <escurel-page-as-ui
                  .model=${this.activePageModel}
                  .hostCapabilities=${this.pageCapabilities}
                  .hideViewToggle=${!0}
                  .hasSideRail=${!0}
                  @escurel-message=${this.onPageMessage}
                ></escurel-page-as-ui>
                ${this.renderConnectionsSection()}
              </div>
            `}
      </main>
    `}knownEditorPages(){let e=[],t=new Set;for(let[n,s]of Object.entries(this.instancesBySkill))for(let a of s){if(t.has(a.page_id))continue;t.add(a.page_id);let l=a.frontmatter?.title??a.frontmatter?.name,d=typeof l=="string"&&l.trim()?l.trim():void 0;e.push({pageId:a.page_id,skill:a.skill||n,id:q(a.page_id,a.skill||n),...d?{title:d}:{}})}return e}inferEdgeSkill(e){let t=e.page_id.trim().replace(/\\/g,"/"),n=nt(t);if(n)return n;if(e.skill&&e.skill.trim())return e.skill.trim();let s=t.split("/").filter(Boolean),a=s.indexOf("instances");return a>=0&&s[a+1]?s[a+1]:"other"}connectionDedupKey(e){let t=e.page_id.trim().replace(/\\/g,"/"),n=this.inferEdgeSkill(e),s=q(t.replace(/\.md$/i,""),n);return`${n}::${s}`.toLowerCase().trim()}renderPageDraftBanner(e){let t=this.drafts.filter(a=>a.target_page_id===e);if(!t.length)return c;let n=t.length,s=t[0];return o`
      <div class="page-draft-banner" data-page-draft-banner role="status">
        <span>
          ${n} pending draft${n===1?"":"s"} for this page — Review in Inbox
        </span>
        <button
          type="button"
          data-action="open-inbox-draft"
          @click=${()=>this.dispatchEvent(new CustomEvent("escurel-open-inbox-draft",{detail:{draftId:s.draft_id},bubbles:!0,composed:!0}))}
        >
          Review in Inbox
        </button>
      </div>
    `}renderConnectionsSection(){let e=this.neighbours?.inbound??[],t=this.neighbours?.outbound??[];if(!e.length&&!t.length)return c;let n=h=>{let u=h.trim().replace(/\\/g,"/");return u.startsWith("markdown/")?2:u.includes("/")?1:0},s=(h,u)=>{let f=n(u.page_id)>n(h.page_id)?u:h,m=f===u?h:u,x=f.title||m.title,k=nt(f.page_id.trim().replace(/\\/g,"/"))??f.skill??m.skill;return f===h&&x===h.title&&k===h.skill?h:{...f,title:x,skill:k}},a=new Map;for(let h of e){let u=this.connectionDedupKey(h),f=a.get(u);f?(f.hasInbound=!0,f.edge=s(f.edge,h)):a.set(u,{edge:h,hasInbound:!0,hasOutbound:!1})}for(let h of t){let u=this.connectionDedupKey(h),f=a.get(u);f?(f.hasOutbound=!0,f.edge=s(f.edge,h)):a.set(u,{edge:h,hasInbound:!1,hasOutbound:!0})}let l=[...a.values()],d=new Map;for(let h of l){let u=this.inferEdgeSkill(h.edge),f=d.get(u);f?f.push(h):d.set(u,[h])}let p=[...d.entries()].sort((h,u)=>h[1].length!==u[1].length?u[1].length-h[1].length:h[0].localeCompare(u[0]));return o`
      <section class="connections-section" data-connections-section aria-label="Connections">
        <div class="section-heading">
          <span>Connections</span>
          <span class="count-badge">${l.length}</span>
        </div>
        <div class="connections-groups">
          ${p.map(([h,u])=>{let m=this.skills.find(x=>x.id===h)?.title??h;return o`
              <div class="connection-group" data-connection-skill=${h}>
                <div class="connection-group-head">
                  <span class="row-ellipsis">${m}</span>
                  <span class="count-badge">${u.length}</span>
                </div>
                ${u.map(({edge:x,hasInbound:k,hasOutbound:y})=>{let b=k&&y?"\u2194":k?"\u2190":"\u2192",_=k&&y?"Bidirectional link":k?"Incoming link":"Outgoing link";return o`
                    <button
                      type="button"
                      class="connection-link"
                      data-connection-page=${x.page_id}
                      @click=${()=>void this.openEdge(x)}
                    >
                      <span class="row-ellipsis">${this.edgeTitle(x)}</span>
                      <span class="connection-dir" title=${_} aria-label=${_}>${b}</span>
                    </button>
                  `})}
              </div>
            `})}
        </div>
      </section>
    `}isPageDeletable(e){if(!this.canDeletePage||!this.transport?.deletePage)return!1;if(e.kind==="skill"){let t=this.skills.find(n=>n.id===e.skillId);return!!(t&&t.layer==="overlay"&&!Me(t.id))}if(e.kind==="page"&&this.activePage){let t=this.activePage.page?.skill??"";if(Me(t))return!1;let n=this.skills.find(l=>l.id===t);if(String(this.activePage.frontmatter?.layer??n?.layer??"overlay").startsWith("base@"))return!1;let a=n?.backend?.kind;return!(a==="sql_view"||a==="openapi"||a==="mcp")}return!1}async executeDeletePage(e,t,n,s){if(!(!this.transport?.deletePage||this.deleting)){this.deleting=!0,this.errorMessage="",this.statusMessage="";try{let a=await this.transport.deletePage(e);if(a?.ok===!1){let l=a.issues?.map(d=>d.message).filter(Boolean).join("; ")||`Could not delete ${t}.`;this.errorMessage=l,this.confirmDeletePageId=void 0;return}this.confirmDeletePageId=void 0,n==="page"&&s?this.openSkill(s):this.navigate({kind:"home"}),this.statusMessage=`Deleted: ${t}`,await this.bootstrap({preserveView:!0})}catch(a){this.errorMessage=oe(a),this.confirmDeletePageId=void 0}finally{this.deleting=!1}}}buildRailAbout(){let e=this.activeView,t=this.activePage;if(e.kind==="page"&&t?.page){let s=this.skills.find(p=>p.id===t.page?.skill)?.autonomy??"review",l=[{label:"Review",value:s==="auto"?"Auto-updated":s==="confirm"?"Confirm first":"Approval req."}];t.page.last_written_by&&l.push({label:"Updated",value:t.page.last_written_by});let d=[{label:"Skill",value:t.page.skill},{label:"Page ID",value:t.page.page_id}];return t.content_sha256&&d.push({label:"SHA-256",value:t.content_sha256.slice(0,16)}),{about:l,technical:d}}if(e.kind==="skill"){let s=this.skills.find(l=>l.id===e.skillId)?.autonomy??"review",a=s==="auto"?"Auto-updated":s==="confirm"?"Confirm first":"Approval req.";return{about:[{label:"Records",value:String((this.instancesBySkill[e.skillId]??[]).length)},{label:"Review",value:a}],technical:[{label:"Skill",value:e.skillId},{label:"Page ID",value:`markdown/skills/${e.skillId}.md`}]}}return e.kind==="draft"&&this.activeDraft?{about:[{label:"Target",value:q(this.activeDraft.target_page_id)},{label:"Status",value:this.activeDraft.status},{label:"Author",value:this.activeDraft.author==="anonymous"?"Local agent":this.activeDraft.author}],technical:[{label:"Draft ID",value:this.activeDraft.draft_id},{label:"Page ID",value:this.activeDraft.target_page_id}]}:{about:[{label:"Skills",value:String(this.userSkills.length)},...this.canListDrafts?[{label:"Pending drafts",value:String(this.drafts.length)}]:[]],technical:[]}}renderContextRail(){let e=this.activeView,t=this.neighbours?.inbound??[],n=this.neighbours?.outbound??[],s=[...t.map(u=>({direction:"inbound",title:this.edgeTitle(u),edge:u})),...n.map(u=>({direction:"outbound",title:this.edgeTitle(u),edge:u}))],{about:a,technical:l}=this.buildRailAbout(),d=e.kind==="page"?e.pageId:"",p=e.kind==="skill"?e.skillId:e.kind==="page"?this.activePage?.page?.skill??e.pageId.split("/")[1]??"":"",h=e.kind==="page"?this.activePageModel?.actions??[]:e.kind==="skill"?(this.skills.find(u=>u.id===e.skillId)?.actions??[]).filter(u=>u.kind==="event"&&u.event).map(u=>({skill:u.event,label:u.label})):[];return o`
      <aside class="pane-context" aria-label="Run and info rail">
        <escurel-run-rail
          .transport=${this.transport}
          .viewKind=${e.kind}
          .pageId=${d}
          .skillId=${p}
          .skills=${this.skills}
          .runtimes=${this.runtimes}
          .followUpActions=${h}
          .recentRuns=${this.recentRuns}
          .links=${s}
          .aboutRows=${a}
          .technicalRows=${l}
          .canShowRuns=${ye(this.hostCapabilities,"show-runs")}
          .canOpenRun=${ye(this.hostCapabilities,"open-run")}
          .compactMobile=${this.compactMobile}
          @escurel-rail-close=${()=>this.closeContextRail()}
          @escurel-rail-open-edge=${u=>void this.openEdge(u.detail.edge)}
          @escurel-rail-open-run=${u=>this.askHost("open-run",{runId:u.detail.runId})}
          @escurel-rail-show-runs=${u=>this.askHost("show-runs",{pageId:u.detail.pageId})}
          @escurel-rail-triggered=${u=>{this.statusMessage=`Queued run event ${u.detail.eventId}.`,d&&this.refreshRecentRunsForPage(d),this.dispatchEvent(new CustomEvent("escurel-run-triggered",{bubbles:!0,composed:!0,detail:{source:"explorer-rail",eventId:u.detail.eventId,runId:u.detail.runId}}))}}
        ></escurel-run-rail>
      </aside>
    `}render(){let e=["shell",this.contextOpen?"context-open":"",this.compactMobile?"compact-mobile":"",this.mobileDetailOpen?"detail-open":""].filter(Boolean).join(" ");return o`
      <div
        class=${e}
        @click=${this.onShellClick}
      >
        ${this.renderCatalogue()} ${this.renderDocument()} ${this.renderContextRail()}
      </div>
    `}};g([w({attribute:!1})],F.prototype,"hostCapabilities",2),g([w({type:Boolean})],F.prototype,"showDraftsInSidebar",2),g([w({type:Boolean,attribute:"compact-mobile",reflect:!0})],F.prototype,"compactMobile",2),g([w({attribute:!1})],F.prototype,"transport",2),g([w({type:String})],F.prototype,"initialPageId",2),g([w({type:String})],F.prototype,"initialSkillId",2),g([w({type:String})],F.prototype,"initialDraftId",2),g([v()],F.prototype,"skills",2),g([v()],F.prototype,"instancesBySkill",2),g([v()],F.prototype,"expandedSkills",2),g([v()],F.prototype,"loadedSkills",2),g([v()],F.prototype,"loadingSkills",2),g([v()],F.prototype,"drafts",2),g([v()],F.prototype,"canListDrafts",2),g([v()],F.prototype,"canDeletePage",2),g([v()],F.prototype,"confirmDeletePageId",2),g([v()],F.prototype,"deleting",2),g([v()],F.prototype,"searchQuery",2),g([v()],F.prototype,"searchHits",2),g([v()],F.prototype,"searching",2),g([v()],F.prototype,"activeView",2),g([v()],F.prototype,"activePage",2),g([v()],F.prototype,"activePageModel",2),g([v()],F.prototype,"activeDraft",2),g([v()],F.prototype,"activeDraftDiff",2),g([v()],F.prototype,"neighbours",2),g([v()],F.prototype,"recentRuns",2),g([v()],F.prototype,"contextOpen",2),g([v()],F.prototype,"isWideViewport",2),g([v()],F.prototype,"mobileDetailOpen",2),g([v()],F.prototype,"rawMode",2),g([v()],F.prototype,"rawContent",2),g([v()],F.prototype,"saving",2),g([v()],F.prototype,"loadingPage",2),g([v()],F.prototype,"loadingLink",2),g([v()],F.prototype,"statusMessage",2),g([v()],F.prototype,"errorMessage",2),g([v()],F.prototype,"loaded",2),g([v()],F.prototype,"runtimes",2),g([v()],F.prototype,"deciding",2),g([v()],F.prototype,"decidingAction",2),g([v()],F.prototype,"confirmDiscard",2),g([v()],F.prototype,"diffError",2),g([v()],F.prototype,"failedSkills",2),g([v()],F.prototype,"draftsFailed",2);function Xr(r){let i=/^---\r?\n([\s\S]*?)\r?\n---/.exec(r.content??"")?.[1];return(/^(?:title|name):[ \t]*(.+)$/m.exec(i??"")?.[1]??/^#[ \t]+(.+)$/m.exec(r.content??"")?.[1])?.trim().replace(/^(["'])(.*)\1$/,"$2")||q(r.target_page_id)}function es(r){return{id:r||"page",description:"",required_frontmatter:[],optional_frontmatter:[],is_event_typed:!1,visibility:"public",owner_field:null,backend:{kind:"git"},capabilities:{writable:!0,granularity:"page",search:"hybrid",supports_crdt:!1},layer:"overlay",autonomy:"review"}}customElements.get("escurel-knowledge-explorer")||customElements.define("escurel-knowledge-explorer",F);function ts(r,i){let e=Array.from(r);if(e.length<=i)return r;if(i<=0)return"";if(i===1)return"\u2026";let t=i-1,n=Math.ceil(t/2),s=t-n;return`${e.slice(0,n).join("")}\u2026${s>0?e.slice(-s).join(""):""}`}function rs(r){let i=[],e=0;for(let t of r.matchAll(/\[\[([^[\]]+)\]\]/g)){t.index>e&&i.push({text:r.slice(e,t.index)});let[n="",s]=t[1].split("|"),a=n.split("::").pop().split(/[#@]/)[0];i.push({wikilink:t[0],label:s?.trim()||a.trim()||n}),e=t.index+t[0].length}return e<r.length&&i.push({text:r.slice(e)}),i}function Ve(r){switch(r){case"cancel":return{message:"Cancel this run?",detail:"Work already done is kept. The run stops and shows as cancelled.",button:"Cancel run"};case"pause":return{message:"Pause agents for the whole tenant?",detail:"New work waits until an admin resumes them. Runs in progress finish.",button:"Pause agents"};default:return}}var Jr=class extends L{static{this.properties={detail:{attribute:!1},nodeId:{type:String},confirming:{state:!0}}}static{this.styles=[N,Ft,Ne,B`
      :host {
        display: block;
        padding: 12px 16px;
      }
      .kind {
        display: block;
        color: var(--escurel-muted);
        font-size: 0.85em;
        text-transform: uppercase;
        letter-spacing: 0.04em;
      }
      h2 {
        font-size: 1.2em;
        margin: 2px 0 8px;
      }
      .summary {
        margin: 0 0 12px;
        padding: 8px 10px;
        border-left: 3px solid var(--vscode-focusBorder);
        background: var(--vscode-editorWidget-background, transparent);
      }
      .summary.needs-you {
        border-left-color: var(--vscode-editorWarning-foreground);
      }
      .summary .needs {
        display: inline-block;
        margin-right: 8px;
        padding: 0 8px;
        border: 1px solid var(--vscode-editorWarning-foreground);
        border-radius: 9px;
        color: var(--vscode-editorWarning-foreground);
        font-size: 0.85em;
        font-weight: 600;
      }
      /* A wide, short panel: sections sit side by side instead of one long column. */
      .cols {
        display: grid;
        grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
        gap: 4px 28px;
        align-items: start;
      }
      .cols > section {
        margin-top: 8px;
      }
      .cols > .fields {
        display: grid;
        grid-template-rows: subgrid;
        grid-row: span 2;
      }
      .fields dl {
        grid-row: 2;
        align-self: start;
      }
      details.tech {
        margin-top: 14px;
        color: var(--escurel-muted);
      }
      details.tech summary {
        cursor: pointer;
      }
      details.tech summary:focus-visible {
        outline: 1px solid var(--vscode-focusBorder);
        outline-offset: 2px;
      }
      details.tech dl {
        margin-top: 8px;
      }
      .id {
        font-family: var(--vscode-editor-font-family, monospace);
      }
      button.copy {
        margin-left: 8px;
        padding: 0 6px;
        height: 20px;
        font: inherit;
        font-size: 0.85em;
        color: var(--vscode-button-secondaryForeground);
        background: var(--vscode-button-secondaryBackground);
        border: 1px solid var(--vscode-button-border, var(--vscode-contrastBorder, transparent));
        border-radius: 2px;
        cursor: pointer;
      }
      button.copy:focus-visible {
        outline: 1px solid var(--vscode-focusBorder);
        outline-offset: 1px;
      }
      h3 {
        font-size: 1em;
        margin: 0 0 8px;
      }
      section {
        margin-top: 16px;
      }
      .actions-wrapper {
        margin-bottom: 16px;
        display: flex;
        flex-direction: column;
        gap: 8px;
      }
      .links {
        display: flex;
        flex-wrap: wrap;
        gap: 4px 16px;
        margin: 6px 0 2px;
      }
      .link-button {
        appearance: none;
        background: none;
        border: 0;
        padding: 0;
        font: inherit;
        color: var(--vscode-textLink-foreground);
        text-decoration: underline;
        cursor: pointer;
      }
      .link-button:hover {
        color: var(--vscode-textLink-activeForeground);
      }
      .link-button:focus-visible {
        outline: 1px solid var(--vscode-focusBorder);
        outline-offset: 2px;
      }
      .actions {
        display: flex;
        flex-wrap: wrap;
        gap: 8px;
        align-items: center;
      }
      .control-button {
        appearance: none;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        height: 24px;
        padding: 0 10px;
        font-family: inherit;
        font-size: var(--escurel-font-size-ui, 12px);
        /* Secondary like run detail; only Approve plan is the primary action. */
        color: var(--vscode-button-secondaryForeground);
        background: var(--vscode-button-secondaryBackground);
        border: 1px solid var(--vscode-button-border, var(--vscode-contrastBorder, transparent));
        border-radius: 2px;
        cursor: pointer;
        user-select: none;
        box-sizing: border-box;
      }
      .control-button:hover:not([aria-disabled='true']) {
        background: var(
          --vscode-button-secondaryHoverBackground,
          var(--vscode-button-hoverBackground)
        );
      }
      .control-button.primary {
        color: var(--vscode-button-foreground);
        background: var(--vscode-button-background);
      }
      .control-button.primary:hover:not([aria-disabled='true']) {
        background: var(--vscode-button-hoverBackground);
      }
      .control-button:focus-visible {
        outline: 1px solid var(--vscode-focusBorder);
        outline-offset: 1px;
      }
      .control-button[aria-disabled='true'] {
        opacity: 0.5;
        cursor: not-allowed;
      }
      .control-hint {
        flex-basis: 100%;
        margin: 0;
        font-size: 0.9em;
        color: var(--escurel-muted);
      }
      dl {
        display: grid;
        grid-template-columns: minmax(70px, 140px) minmax(0, 1fr);
        align-items: baseline;
        gap: 6px 12px;
        margin: 0;
      }
      dt {
        color: var(--escurel-muted);
      }
      dd {
        margin: 0;
        overflow-wrap: anywhere;
      }
      button.wikilink {
        max-width: 100%;
        margin: 0 2px 2px 0;
        padding: 0 8px;
        border: 1px solid var(--escurel-border);
        border-radius: 9px;
        background: none;
        color: var(--vscode-textLink-foreground);
        font: inherit;
        text-align: left;
        overflow-wrap: break-word;
        cursor: pointer;
      }
      button.wikilink:focus-visible {
        outline: 1px solid var(--vscode-focusBorder);
        outline-offset: 1px;
      }
      /* In a narrow rail two columns leave a value a few letters per line: put it under its label. */
      @container (max-width: 340px) {
        .cols {
          grid-template-columns: minmax(0, 1fr);
        }
        dl {
          grid-template-columns: minmax(0, 1fr);
          gap: 0;
        }
        dd {
          margin-bottom: 8px;
        }
      }
      .tone-ok {
        color: var(--vscode-charts-green);
      }
      .tone-warn {
        color: var(--vscode-editorWarning-foreground);
      }
      .tone-error {
        color: var(--vscode-errorForeground);
      }
      .body {
        white-space: pre-wrap;
        overflow-wrap: anywhere;
      }
    `]}send(i){this.dispatchEvent(new CustomEvent("escurel-message",{detail:i,bubbles:!0,composed:!0}))}onStartSkill(i,e,t){this.send({type:"start-skill",skill:i,pageId:e,mode:t})}onSelectSkill(i,e,t){t==="skill"?this.send({type:"view-skill",skill:i}):this.send({type:"start-skill",skill:i,pageId:e,mode:t})}onRunControl(i){if(Ve(i)&&this.confirming!==i){this.confirming=i;return}this.confirming=void 0;let e=this.nodeId??this.detail?.actions?.runId;this.send({type:"run-control",action:i,runId:e})}renderSkillActions(i){return o`
      <div class="actions skills" role="group" aria-label="Skills">
        ${i.actions.map(e=>o`
            <escurel-split-button
              class="skill-button"
              noun="skill"
              .label=${e.label}
              title=${`Starts skill ${e.skill} with an agent on this page`}
              .header=${`skill ${e.skill}`}
              .items=${qn}
              @primary=${()=>this.onStartSkill(e.skill,i.pageId,"background")}
              @select=${t=>this.onSelectSkill(e.skill,i.pageId,t.detail)}
            ></escurel-split-button>
          `)}
      </div>
    `}renderControlActions(i){let e=i.find(t=>!t.enabled&&t.disabledReason)?.disabledReason;return o`
      <div class="actions controls" role="group" aria-label="Run controls">
        ${i.map(t=>o`
            <button
              class="control-button ${t.action==="approve"?"primary":""}"
              aria-disabled=${t.enabled?c:"true"}
              title=${t.disabledReason??t.hint??t.label}
              aria-describedby=${!t.enabled&&t.disabledReason?"control-hint":c}
              @click=${()=>t.enabled&&this.onRunControl(t.action)}
            >
              ${t.label}
            </button>
          `)}
        ${e?o`<p class="control-hint" id="control-hint">${e}</p>`:c}
        ${this.confirming&&Ve(this.confirming)?Te(Ve(this.confirming),()=>this.onRunControl(this.confirming),()=>this.confirming=void 0):c}
      </div>
    `}renderActions(i){if(!i)return c;let e=!!i.skills?.actions?.length,t=!!i.controls?.length;return!e&&!t?c:o`
      <div class="actions-wrapper">
        ${e?this.renderSkillActions(i.skills):c}
        ${t?this.renderControlActions(i.controls):c}
      </div>
    `}copy(i,e){navigator.clipboard?.writeText(e).catch(()=>{}),this.dispatchEvent(new CustomEvent("escurel-copied",{detail:i,bubbles:!0,composed:!0}))}renderValue(i){return i.tech&&i.v.length>24?o`<span class="id" title=${i.v}>${ts(i.v,24)}</span
      ><button
        type="button"
        class="copy"
        aria-label=${`Copy ${i.k}`}
        @click=${()=>this.copy(i.k,i.v)}
      >
        Copy
      </button>`:o`${rs(i.v).map(t=>"text"in t?t.text:o`<button
              type="button"
              class="wikilink"
              title=${t.wikilink}
              @click=${()=>this.send({type:"open-wikilink",wikilink:t.wikilink})}
            >
              ${t.label}
            </button>`)}`}renderRows(i){return o`<dl>
      ${i.map(e=>o`<dt>${e.k}</dt>
            <dd class=${e.tone?`tone-${e.tone}`:""}>${this.renderValue(e)}</dd>`)}
    </dl>`}render(){let i=this.detail;if(!i)return c;let e=i.rows.filter(s=>!s.tech&&s.v.trim()),t=i.rows.filter(s=>s.tech&&s.v.trim()),n=i.side.filter(s=>s.v.trim());return o`
      ${i.kindLabel?o`<span class="kind">${i.kindLabel}</span>`:c}
      <h2>${i.title}</h2>
      ${i.body?.trim()?o`<section>
              <h3>${i.bodyTitle}</h3>
              <div
                class="body"
                @escurel-wikilink=${s=>this.send({type:"open-wikilink",wikilink:s.detail})}
              >${ee(i.body)}</div>
            </section>`:c}
      ${i.summary?.trim()?o`<p class="summary ${i.needsYou?"needs-you":""}">
              ${i.needsYou?o`<span class="needs">Needs you</span>`:c}${i.summary}
            </p>`:c}
      ${i.links?.length?o`<nav class="links" aria-label="Go to">
              ${i.links.map(s=>o`<button
                    class="link-button"
                    data-link=${s.id}
                    @click=${()=>this.send({type:"open-link",nodeId:this.nodeId??"",link:s.id})}
                  >
                    ${s.label}
                  </button>`)}
            </nav>`:c}
      ${this.renderActions(i.actions)}
      <div class="cols">
        ${e.length?o`<section class="fields">${this.renderRows(e)}</section>`:c}
        ${n.length?o`<section class="side fields">
                <h3>${i.sideTitle}</h3>
                ${this.renderRows(n)}
              </section>`:c}
        ${i.body?.trim()?o`<section>
                <h3>${i.bodyTitle}</h3>
                <div class="body">${i.body}</div>
              </section>`:c}
      </div>
      ${t.length?o`<details class="tech">
              <summary>Technical details</summary>
              ${this.renderRows(t)}
            </details>`:c}
    `}};customElements.get("escurel-thread-inspector")||customElements.define("escurel-thread-inspector",Jr);var Zr=class extends L{constructor(){super(...arguments);this.onKeydown=e=>{e.key!=="Escape"||e.defaultPrevented||!this.shown||this.emit({type:"focus-canvas",rootEventId:this.shown.rootEventId})}}static{this.properties={shown:{attribute:!1},hostCapabilities:{attribute:!1}}}static{this.styles=[N,B`
      :host {
        display: block;
        height: 100%;
        overflow: auto;
        container-type: inline-size;
        box-sizing: border-box;
      }
      .empty {
        display: flex;
        align-items: center;
        gap: 14px;
        margin: 0;
        padding: 20px 16px;
        color: var(--escurel-muted);
      }
      .explain {
        display: block;
        margin: 6px 8px 4px auto;
        padding: 2px 6px;
        color: var(--vscode-textLink-foreground);
      }
      .empty svg {
        flex: none;
        width: 28px;
        height: 28px;
      }
      .empty p {
        margin: 0;
      }
      .empty .hint {
        font-size: 0.9em;
      }
    `]}connectedCallback(){super.connectedCallback(),this.addEventListener("keydown",this.onKeydown)}disconnectedCallback(){this.removeEventListener("keydown",this.onKeydown),super.disconnectedCallback()}emit(e){this.dispatchEvent(new CustomEvent("escurel-message",{detail:e,bubbles:!0,composed:!0}))}onInspectorMessage(e){e.stopPropagation();let t=this.shown,n=e.detail;t&&(n.type!=="start-skill"&&n.type!=="view-skill"&&n.type!=="run-control"&&n.type!=="open-link"&&n.type!=="open-wikilink"||this.emit({type:"details-action",rootEventId:t.rootEventId,message:n}))}render(){let e=this.shown,t=ye(this.hostCapabilities,"explain-view")?o`<button
      class="explain"
      aria-label="Explain this view"
      title="Explain this view"
      @click=${()=>this.emit({type:"explain-view"})}
    >Explain this view</button>`:c;return e?o`${t}<escurel-thread-inspector
      .nodeId=${e.nodeId}
      .detail=${e.detail}
      @escurel-message=${this.onInspectorMessage}
    ></escurel-thread-inspector>`:o`${t}<div class="empty">
        <svg
          viewBox="0 0 16 16"
          fill="none"
          stroke="currentColor"
          stroke-width="1.2"
          aria-hidden="true"
        >
          <rect x="1.5" y="2.5" width="5" height="4" rx="0.8" />
          <rect x="9.5" y="9.5" width="5" height="4" rx="0.8" />
          <path d="M6.5 4.5h3v7h0" />
        </svg>
        <div>
          <p>Select a node in a thread to see its details.</p>
          <p class="hint">Click a card on the canvas, or press Enter on it.</p>
          <p class="hint how">
            How things connect: a signal starts a run (a skill at work); the run proposes changes;
            promoted changes become pages, which belong to a skill. Open any node's links to move
            between them.
          </p>
        </div>
      </div>`}};customElements.get("escurel-details")||customElements.define("escurel-details",Zr);var hl=4e3,ti=16e3,is=24e3,gl=/\x1B(?:[@-Z\\-_]|\[[0-?]*[ -/]*[@-~])/g,fl=new Set(["tool_call","tool_result","message","error","command","thinking","progress","system","result","stderr"]);function Le(r){return r.replace(gl,"")}function ns(r){let i=atob(r),e=Uint8Array.from(i,t=>t.charCodeAt(0));return new TextDecoder("utf-8").decode(e)}function ml(r){if(typeof r!="string")return"message";let i=r.trim().toLowerCase();if(fl.has(i))return i;switch(i){case"assistant":case"text":case"stdout":return"message";case"tool_use":case"tool":return"tool_call";case"tool_output":return"tool_result";case"thought":case"reasoning":return"thinking";case"status":case"step":return"progress";case"info":case"warn":case"warning":case"init":return"system";case"final":case"outcome":return"result";default:return"message"}}function Ct(r){switch(r){case"tool_call":case"tool_result":case"command":return"tools";case"error":case"stderr":return"errors";default:return"output"}}function ss(r){return!Number.isFinite(r)||r<0?"0 B":r<1024?`${Math.round(r)} B`:r<1024*1024?`${(r/1024).toFixed(1).replace(/\.0$/,"")} KB`:`${(r/(1024*1024)).toFixed(1).replace(/\.0$/,"")} MB`}function ei(r){if(r===null)return"null";if(typeof r=="string"){let i=M(Le(r),48);return JSON.stringify(i)}if(typeof r=="number"||typeof r=="boolean")return String(r);if(Array.isArray(r))return`[${r.length} item${r.length===1?"":"s"}]`;if(typeof r=="object"){let i=Object.keys(r);return i.length===0?"{}":`{${i.slice(0,2).map(t=>`${t}: ${vl(r[t])}`).join(", ")}${i.length>2?", \u2026":""}}`}return String(r)}function vl(r){return r===null?"null":typeof r=="string"?JSON.stringify(M(Le(r),28)):typeof r=="number"||typeof r=="boolean"?String(r):Array.isArray(r)?`[${r.length}]`:"{\u2026}"}function os(r){if(Array.isArray(r)){if(r.length===0)return"[]";let i=ei(r[0]);return r.length===1?`[${i}]`:`[${i}, \u2026 (${r.length} items)]`}if(r&&typeof r=="object"){let i=Object.entries(r);if(i.length===0)return"{}";let e=i.slice(0,4).map(([n,s])=>`${n}: ${ei(s)}`),t=i.length>4?`, +${i.length-4} more`:"";return M(`${e.join(", ")}${t}`,140)}return ei(r)}function ri(r){let i=r.trim();if(!i||i[0]!=="{"&&i[0]!=="[")return null;try{let e=JSON.parse(i);return e===null||typeof e!="object"?null:{compact:os(e),pretty:JSON.stringify(e,null,2)}}catch{return null}}function bl(r){for(let i of["input","args","arguments","output","payload","detail","data"])if(r[i]!==void 0&&r[i]!==null)return r[i]}function xl(r){if(r!=null){if(typeof r=="string")return he(Le(r),is).trim()||void 0;try{let i=JSON.stringify(r,null,2);return he(Le(i),is)}catch{return}}}function yl(r){for(let i of["summary","message","content","error","result"])if(typeof r[i]=="string"&&r[i]!=="")return r[i];return""}function kl(r){if(typeof r.text=="string"&&r.text.trim()!=="")return he(Le(r.text),ti).trim()||void 0}function wl(r){if(typeof r.ts=="string"&&r.ts.trim()){let i=ne(r.ts);return{...i?{ms:i.getTime()}:{},ts:M(r.ts,64)}}if(typeof r.timestamp=="string"&&r.timestamp.trim()){let i=ne(r.timestamp);return{...i?{ms:i.getTime()}:{},ts:M(r.timestamp,64)}}if(typeof r.at_ms=="number"&&Number.isFinite(r.at_ms))return{ms:r.at_ms};if(typeof r.at=="string"&&r.at.trim()){let i=ne(r.at);return{...i?{ms:i.getTime()}:{},ts:M(r.at,64)}}return{}}function as(r){let i=r.split(/\r?\n/).filter(n=>n.trim().length>0),e=[];for(let[n,s]of i.entries()){if(e.length>=hl)break;let a;try{let I=JSON.parse(s);I&&typeof I=="object"&&!Array.isArray(I)&&(a=I)}catch{}if(!a){e.push({i:0,kind:"message",attempt:1,summary:he(Le(s),ti).trim(),rawLine:s,line:n});continue}let l=ml(a.kind??a.type),d=typeof a.attempt=="number"&&Number.isFinite(a.attempt)&&a.attempt>=1?Math.floor(a.attempt):1,p=typeof a.name=="string"?a.name:typeof a.tool=="string"?a.tool:void 0,h=p?M(Le(p),160):void 0,u=typeof a.args_digest=="string"?a.args_digest:typeof a.digest=="string"?a.digest:void 0,f=u?M(Le(u),120):void 0,m=bl(a),x=xl(m),k=kl(a),y=yl(a),b=y?he(Le(y),ti).trim():k??"";!b&&m!==void 0&&(b=os(m));let{ms:_,ts:E}=wl(a);e.push({i:0,kind:l,attempt:d,...h?{name:h}:{},...f?{digest:f}:{},summary:b,...k&&k!==b?{text:k}:{},...x?{detail:x}:{},...E?{ts:E}:{},rawLine:s,..._!==void 0?{at:_}:{},line:n})}let t=e.reduce((n,s)=>s.at===void 0?n:n===void 0?s.at:Math.min(n,s.at),void 0);return e.map(({at:n,line:s,...a},l)=>({...a,i:l,...n!==void 0&&t!==void 0?{offsetMs:Math.max(0,n-t)}:{}}))}var ps=[{kind:"tool_call",glyph:"\u2192",word:"Tool call",plural:"Tool calls"},{kind:"tool_result",glyph:"\u2190",word:"Result",plural:"Results"},{kind:"message",glyph:"\xB6",word:"Message",plural:"Messages"},{kind:"thinking",glyph:"\u25E6",word:"Thinking",plural:"Thinking"},{kind:"progress",glyph:"\xB7",word:"Progress",plural:"Progress"},{kind:"system",glyph:"i",word:"System",plural:"System"},{kind:"result",glyph:"\u2713",word:"Result",plural:"Final results"},{kind:"error",glyph:"!",word:"Error",plural:"Errors"},{kind:"stderr",glyph:"!",word:"Stderr",plural:"Stderr"},{kind:"command",glyph:"$",word:"Command",plural:"Commands"}],$l=new Map(ps.map(r=>[r.kind,r])),_l={kind:"message",glyph:"\xB6",word:"Message",plural:"Messages"},Rl=/(?:^|\n)(?:#{1,6} |[-*+] |\d+[.)] |> |```|---)|\*\*|`|\[[^\]]+\]\([^)]+\)|\[\[[^\]]+\]\]|\n\n/;function hs(r){return $l.get(r)??_l}function Mt(r){if(r.kind==="message"){let i=r.name?.trim().toLowerCase();if(i==="thinking"||i==="result"||i==="progress")return i}return r.kind==="error"&&r.name?.trim().toLowerCase()==="stderr"?"stderr":r.kind}function ii(r){return r.kind==="error"||r.kind==="stderr"}function Il(r){return r.kind==="tool_call"||r.kind==="tool_result"||r.kind==="command"}function gr(r){switch(Mt(r)){case"thinking":return{glyph:"\u25E6",word:"Thinking"};case"progress":return{glyph:"\xB7",word:"Progress"};case"result":return{glyph:"\u2713",word:"Final result"};case"stderr":return{glyph:"!",word:"Stderr"};default:{let e=hs(r.kind);return{glyph:e.glyph,word:e.word}}}}function ls(r,i=120){let e=r.replace(/\r\n?/g,`
`).split(`
`).find(t=>t.trim().length>0)?.trim()??"";return e.length<=i?e:`${e.slice(0,i-1)}\u2026`}function ds(r,i){let e=/^(mcp__[^_]+__)(.+)$/.exec(r);return e?o`<span class="name" title=${i}
      ><span class="name-ns">${e[1]}</span>${e[2]}</span
    >`:o`<span class="name" title=${i}>${r}</span>`}function cs(r){return r?Rl.test(r)?o`<div class="summary md">${ee(r)}</div>`:o`<div class="summary plain-text">${r}</div>`:o``}function us(r){return r.raw!==void 0?r.raw:r.records.map(i=>{if(i.rawLine)return i.rawLine;let e={...i.ts?{ts:i.ts}:{},attempt:i.attempt,kind:i.kind,...i.name?{name:i.name}:{},...i.digest?{args_digest:i.digest}:{},summary:i.summary,...i.text?{text:i.text}:{}};return JSON.stringify(e)}).join(`
`)}function Sl(r){return r.map(i=>{let e=i.offsetMs!==void 0?`+${ct(i.offsetMs,{tenths:!0})} `:"",t=gr(i).word,n=i.name&&!["thinking","result","progress","stderr"].includes(i.name)?` ${i.name}`:"",s=i.detail??i.text??i.summary;return`[attempt ${i.attempt}] ${e}${t}${n}: ${s}`.trim()}).join(`
`)}var _e=class extends L{constructor(){super(...arguments);this.runId="";this.showLocalLogAction=!1;this.category="all";this.hiddenKinds=new Set;this.searchQuery="";this.viewMode="pretty";this.copied=!1}static{this.styles=[N,ce,B`
      :host {
        display: block;
      }

      .toolbar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
        padding: 8px 10px;
        margin: 0 0 8px;
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        background: var(--vscode-sideBar-background, var(--vscode-editorWidget-background, #f8fafc));
      }

      .segmented {
        display: inline-flex;
        border: 1px solid var(--escurel-border);
        border-radius: 6px;
        overflow: hidden;
        background: var(--vscode-editor-background, #ffffff);
      }

      .segmented button {
        font: inherit;
        font-size: 0.88em;
        border: 0;
        border-radius: 0;
        padding: 4px 9px;
        background: transparent;
        color: var(--escurel-muted);
        cursor: pointer;
        display: inline-flex;
        align-items: center;
        gap: 4px;
        white-space: nowrap;
      }

      .segmented button + button {
        border-left: 1px solid var(--escurel-border);
      }

      .segmented button:hover {
        background: var(--vscode-list-hoverBackground, rgba(15, 23, 42, 0.04));
        color: var(--vscode-foreground);
      }

      .segmented button[aria-pressed='true'] {
        background: var(--vscode-list-inactiveSelectionBackground, rgba(11, 79, 74, 0.09));
        color: var(--vscode-foreground);
        font-weight: 600;
      }

      .pill-count {
        font-size: 0.85em;
        color: var(--escurel-muted);
        font-variant-numeric: tabular-nums;
      }

      .tx-search {
        flex: 1 1 160px;
        min-width: 120px;
        max-width: 280px;
        font: inherit;
        font-size: 0.9em;
        padding: 4px 8px;
        border-radius: 6px;
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        background: var(--vscode-input-background, var(--vscode-editor-background, #ffffff));
        color: var(--vscode-input-foreground, var(--vscode-foreground));
      }

      .tx-search:focus-visible {
        outline: 2px solid var(--vscode-focusBorder);
        outline-offset: -1px;
      }

      .toolbar-right {
        display: inline-flex;
        align-items: center;
        gap: 6px;
        margin-left: auto;
      }

      .tx-btn {
        font: inherit;
        font-size: 0.88em;
        color: var(--vscode-button-secondaryForeground, var(--vscode-foreground));
        background: var(--vscode-button-secondaryBackground, var(--vscode-editor-background));
        border: 1px solid var(--vscode-button-border, var(--escurel-border));
        border-radius: 6px;
        padding: 4px 10px;
        cursor: pointer;
        white-space: nowrap;
      }

      .tx-btn:hover:not([aria-disabled='true']) {
        background: var(--vscode-button-secondaryHoverBackground, var(--vscode-list-hoverBackground));
      }

      button:focus-visible,
      summary:focus-visible,
      .records:focus-visible {
        outline: 2px solid var(--vscode-focusBorder);
        outline-offset: 2px;
      }

      button[aria-disabled='true'] {
        opacity: 0.55;
        cursor: not-allowed;
      }

      .subtoolbar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
        margin: 0 0 10px;
        font-size: 0.85em;
      }

      .kinds {
        display: flex;
        flex-wrap: wrap;
        gap: 4px;
      }

      .kind-filter {
        font: inherit;
        color: var(--vscode-foreground);
        background: transparent;
        border: 1px solid var(--escurel-border);
        border-radius: 999px;
        padding: 1px 8px;
        cursor: pointer;
      }

      .kind-filter:hover {
        background: var(--vscode-list-hoverBackground, rgba(15, 23, 42, 0.04));
      }

      .kind-filter[aria-pressed='false'] {
        background: transparent;
        color: var(--escurel-muted);
        text-decoration: line-through;
        opacity: 0.72;
      }

      .stepper {
        display: flex;
        align-items: center;
        gap: 6px;
        margin-left: auto;
      }

      .stepper button {
        font: inherit;
        color: var(--vscode-button-secondaryForeground, var(--vscode-foreground));
        background: var(--vscode-button-secondaryBackground, transparent);
        border: 1px solid var(--vscode-button-border, var(--escurel-border));
        border-radius: 6px;
        padding: 2px 8px;
        cursor: pointer;
      }

      .step-status,
      .match-count {
        color: var(--escurel-muted);
        font-variant-numeric: tabular-nums;
      }

      .records {
        list-style: none;
        margin: 0;
        padding: 0;
        display: flex;
        flex-direction: column;
        gap: 6px;
      }

      .attempt-divider {
        display: flex;
        align-items: center;
        gap: 10px;
        margin: 8px 0 2px;
        color: var(--escurel-muted);
        font-size: 0.8em;
        font-weight: 600;
        text-transform: uppercase;
        letter-spacing: 0.04em;
      }

      .attempt-divider:first-child {
        margin-top: 0;
      }

      .attempt-divider::after {
        content: '';
        flex: 1;
        height: 1px;
        background: var(--escurel-border);
      }

      .record {
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        padding: 8px 12px;
        background: var(--vscode-editor-background, #ffffff);
      }

      .record[aria-current='step'] {
        background: var(--vscode-list-inactiveSelectionBackground);
        outline: 1px solid var(--vscode-focusBorder);
      }

      .record[data-role='thinking'],
      .record[data-role='progress'],
      .record[data-role='system'] {
        background: var(--vscode-sideBar-background, rgba(15, 23, 42, 0.02));
      }

      .record[data-role='result'] {
        border-left: 3px solid color-mix(in srgb, var(--escurel-run, #047857) 58%, transparent);
      }

      .record.error {
        border-color: color-mix(in srgb, var(--vscode-errorForeground, #b91c1c) 30%, var(--escurel-border));
        border-left: 3px solid color-mix(in srgb, var(--vscode-errorForeground, #b91c1c) 68%, transparent);
        background: color-mix(in srgb, var(--vscode-errorForeground, #b91c1c) 4%, var(--vscode-editor-background, #ffffff));
      }

      .record-head {
        display: flex;
        flex-wrap: wrap;
        align-items: baseline;
        gap: 6px 10px;
        margin-bottom: 4px;
      }

      .kind {
        font-weight: 600;
        font-size: 0.88em;
        white-space: nowrap;
        color: var(--vscode-foreground);
      }

      .record[data-role='thinking'] .kind,
      .record[data-role='progress'] .kind,
      .record[data-role='system'] .kind {
        color: var(--escurel-muted);
      }

      .record.error .kind {
        color: var(--vscode-errorForeground);
      }

      .glyph {
        display: inline-block;
        width: 1.1em;
        margin-right: 3px;
        text-align: center;
        opacity: 0.8;
      }

      .name {
        font-family: var(--vscode-editor-font-family, ui-monospace, SFMono-Regular, monospace);
        font-size: 0.9em;
        font-weight: 600;
        padding: 1px 6px;
        border-radius: 5px;
        background: var(--vscode-textCodeBlock-background, rgba(15, 23, 42, 0.05));
        overflow-wrap: anywhere;
      }

      .name-ns {
        font-weight: 400;
        color: var(--escurel-muted);
      }

      .record-meta-right {
        margin-left: auto;
        display: inline-flex;
        align-items: baseline;
        gap: 8px;
        white-space: nowrap;
        color: var(--escurel-muted);
        font-size: 0.84em;
        font-variant-numeric: tabular-nums;
      }

      .offset,
      .when {
        color: var(--escurel-muted);
        font-variant-numeric: tabular-nums;
      }

      .summary {
        line-height: 1.55;
        overflow-wrap: anywhere;
      }

      .summary.plain-text {
        white-space: pre-wrap;
      }

      .record.error .summary {
        color: var(--vscode-foreground);
      }

      .tool-disclosure,
      .thinking-disclosure {
        margin: 0;
      }

      .tool-disclosure > summary,
      .thinking-disclosure > summary {
        list-style: none;
        display: flex;
        flex-wrap: wrap;
        align-items: baseline;
        gap: 6px 8px;
        cursor: pointer;
        user-select: none;
      }

      .tool-disclosure > summary::-webkit-details-marker,
      .thinking-disclosure > summary::-webkit-details-marker {
        display: none;
      }

      .chevron {
        display: inline-block;
        font-size: 0.78em;
        color: var(--escurel-muted);
        transition: transform 0.14s ease;
      }

      details[open] > summary .chevron {
        transform: rotate(90deg);
      }

      .tool-preview {
        flex: 1 1 180px;
        min-width: 0;
        color: var(--escurel-muted);
        font-family: var(--vscode-editor-font-family, ui-monospace, SFMono-Regular, monospace);
        font-size: 0.88em;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }

      .tool-body,
      .thinking-body {
        margin-top: 8px;
        padding-top: 8px;
        border-top: 1px solid var(--escurel-border);
      }

      .tx-json,
      .tx-body-text,
      .tx-raw {
        margin: 0;
        padding: 10px 12px;
        border-radius: 6px;
        background: var(--vscode-textCodeBlock-background, rgba(15, 23, 42, 0.04));
        font-family: var(--vscode-editor-font-family, ui-monospace, SFMono-Regular, monospace);
        font-size: 0.88em;
        line-height: 1.48;
        white-space: pre-wrap;
        overflow-wrap: anywhere;
        overflow: auto;
        max-height: 24em;
      }

      .tx-raw {
        border: 1px solid var(--escurel-border);
        max-height: 44em;
      }

      .tx-digest {
        margin-top: 6px;
        font-size: 0.8em;
        color: var(--escurel-muted);
        font-family: var(--vscode-editor-font-family, ui-monospace, SFMono-Regular, monospace);
      }

      .note {
        color: var(--escurel-muted);
      }

      .empty-card {
        padding: 20px 16px;
        border: 1px dashed var(--escurel-border);
        border-radius: 8px;
        background: var(--vscode-sideBar-background, transparent);
        display: flex;
        flex-direction: column;
        align-items: flex-start;
        gap: 10px;
      }

      .transcript-empty {
        margin: 0;
        color: var(--escurel-muted);
      }

      .transcript-empty.failed {
        color: var(--vscode-errorForeground);
      }

      .empty-actions {
        display: flex;
        flex-wrap: wrap;
        gap: 8px;
      }
    `]}disconnectedCallback(){clearTimeout(this.copyTimer),super.disconnectedCallback()}willUpdate(e){e.has("state")&&this.state?.status!=="ready"&&(this.cursor=void 0)}matchesSearch(e,t){return t?[e.name,e.summary,e.text,e.detail,e.kind,e.ts,e.digest].filter(Boolean).join(`
`).toLowerCase().includes(t):!0}shown(e){let t=this.searchQuery.trim().toLowerCase();return e.filter(n=>this.category!=="all"&&Ct(n.kind)!==this.category||this.hiddenKinds.has(n.kind)?!1:this.matchesSearch(n,t))}selectCategory(e){this.category=e,e==="all"&&(this.hiddenKinds=new Set),this.cursor=void 0}toggleKind(e){let t=new Set(this.hiddenKinds);t.has(e)?t.delete(e):t.add(e),this.hiddenKinds=t,this.cursor=void 0}step(e,t){t!==0&&(this.cursor=Math.min(Math.max(0,e),t-1))}async begin(e){this.step(0,e),await this.updateComplete,this.renderRoot.querySelector(".step-next")?.focus()}onKey(e,t){if(this.cursor===void 0)return;let s={ArrowRight:this.cursor+1,ArrowDown:this.cursor+1,ArrowLeft:this.cursor-1,ArrowUp:this.cursor-1,Home:0,End:t-1}[e.key];s!==void 0&&(e.preventDefault(),this.step(s,t))}emitRetry(){this.dispatchEvent(new CustomEvent("escurel-transcript-retry",{detail:{runId:this.runId},bubbles:!0,composed:!0}))}emitOpenRunnerLog(){this.dispatchEvent(new CustomEvent("escurel-open-runner-log",{detail:{runId:this.runId},bubbles:!0,composed:!0,cancelable:!0}))}async copyLog(e,t){let n=this.viewMode==="raw"?us(e):Sl(t);try{await navigator.clipboard?.writeText(n)}catch{}this.copied=!0,clearTimeout(this.copyTimer),this.copyTimer=setTimeout(()=>{this.copied=!1},1500)}renderEmptyState(e,t){return o`<div class="empty-card">
      <p class="transcript-empty ${t?"failed":""}" role=${t?"alert":"status"}>
        ${e}
      </p>
      <div class="empty-actions">
        <button type="button" class="tx-btn tx-retry" @click=${()=>this.emitRetry()}>
          Retry
        </button>
        ${this.showLocalLogAction?o`<button
              type="button"
              class="tx-btn tx-open-runner-log"
              @click=${()=>this.emitOpenRunnerLog()}
            >
              Open local runner.log
            </button>`:c}
      </div>
    </div>`}renderToolRecord(e,t,n){let s=gr(e),a=e.detail??e.text??e.summary,l=ri(a)??ri(e.summary),d=l?l.compact:ls(e.summary||a),p=l?l.pretty:a,h=e.offsetMs!==void 0?`+${ct(e.offsetMs,{tenths:!0})}`:"";return o`<li
      class="record ${ii(e)?"error":""}"
      data-kind=${e.kind}
      data-role=${Mt(e)}
      aria-current=${n?"step":c}
    >
      <details class="tool-disclosure">
        <summary>
          <span class="chevron" aria-hidden="true">▸</span>
          <span class="kind"
            ><span class="glyph" aria-hidden="true">${s.glyph}</span>${s.word}</span
          >
          ${e.name?ds(e.name,e.digest??e.name):c}
          ${d?o`<span class="tool-preview">${d}</span>`:c}
          <span class="record-meta-right">
            ${t?o`<span class="when">attempt ${e.attempt}</span>`:c}
            ${h?o`<span class="offset" title=${e.ts??""}>${h}</span>`:c}
          </span>
        </summary>
        <div class="tool-body">
          ${p?o`<pre class=${l?"tx-json":"tx-body-text"}>${p}</pre>`:e.digest?o`<p class="note">
                  Arguments are digested for security; inspect the corresponding gateway call in
                  Detail for redacted summaries.
                </p>`:o`<p class="note">No payload recorded for this call.</p>`}
          ${e.digest?o`<div class="tx-digest">Args digest: ${e.digest}</div>`:c}
        </div>
      </details>
    </li>`}renderThinkingRecord(e,t,n){let s=gr(e),a=e.text??e.summary,l=ls(e.summary||a,110),d=a.length<=160&&!a.includes(`
`),p=e.offsetMs!==void 0?`+${ct(e.offsetMs,{tenths:!0})}`:"";return o`<li
      class="record"
      data-kind=${e.kind}
      data-role=${Mt(e)}
      aria-current=${n?"step":c}
    >
      <details class="thinking-disclosure" ?open=${d}>
        <summary>
          <span class="chevron" aria-hidden="true">▸</span>
          <span class="kind"
            ><span class="glyph" aria-hidden="true">${s.glyph}</span>${s.word}</span
          >
          ${!d&&l?o`<span class="tool-preview">${l}</span>`:c}
          <span class="record-meta-right">
            ${t?o`<span class="when">attempt ${e.attempt}</span>`:c}
            ${p?o`<span class="offset" title=${e.ts??""}>${p}</span>`:c}
          </span>
        </summary>
        <div class="thinking-body">${cs(a)}</div>
      </details>
    </li>`}renderStandardRecord(e,t,n){let s=gr(e),a=Mt(e),l=e.text??e.summary,d=e.name&&["thinking","result","progress","stderr"].includes(e.name.trim().toLowerCase()),p=e.offsetMs!==void 0?`+${ct(e.offsetMs,{tenths:!0})}`:"";return o`<li
      class="record ${ii(e)?"error":""}"
      data-kind=${e.kind}
      data-role=${a}
      aria-current=${n?"step":c}
    >
      <div class="record-head">
        <span class="kind"
          ><span class="glyph" aria-hidden="true">${s.glyph}</span>${s.word}</span
        >
        ${e.name&&!d?ds(e.name,e.digest??e.name):c}
        <span class="record-meta-right">
          ${t?o`<span class="when">attempt ${e.attempt}</span>`:c}
          ${p?o`<span class="offset" title=${e.ts??""}>${p}</span>`:c}
        </span>
      </div>
      ${ii(e)?o`<div class="summary plain-text">${l}</div>`:cs(l)}
    </li>`}render(){let e=this.state;if(!e||e.status==="loading")return o`<p class="note" role="status">Loading the transcript…</p>`;if(e.status!=="ready")return this.renderEmptyState(e.message,e.status==="error");if(e.records.length===0)return this.renderEmptyState("The transcript is empty.",!1);let t=this.shown(e.records),n=this.viewMode==="pretty"&&this.cursor!==void 0,s=n?t.slice(0,this.cursor+1):t,a=n?t[this.cursor]:void 0,l=new Set(e.records.map(u=>u.attempt)).size,d={all:e.records.length,output:e.records.filter(u=>Ct(u.kind)==="output").length,tools:e.records.filter(u=>Ct(u.kind)==="tools").length,errors:e.records.filter(u=>Ct(u.kind)==="errors").length},p=this.viewMode==="raw"?us(e):"",h;return o`
      <div class="toolbar">
        <div class="segmented" role="group" aria-label="Filter transcript">
          ${[["all","All",d.all],["output","Output",d.output],["tools","Tools",d.tools],["errors","Errors",d.errors]].map(([u,f,m])=>o`<button
              type="button"
              data-filter=${u}
              aria-pressed=${this.category===u?"true":"false"}
              @click=${()=>this.selectCategory(u)}
            >
              ${f}<span class="pill-count">${m}</span>
            </button>`)}
        </div>
        <input
          type="search"
          class="tx-search"
          aria-label="Search transcript"
          placeholder="Search log…"
          .value=${this.searchQuery}
          @input=${u=>{this.searchQuery=u.target.value,this.cursor=void 0}}
        />
        <div class="toolbar-right">
          ${this.searchQuery.trim()?o`<span class="match-count">${t.length} of ${e.records.length}</span>`:c}
          <div class="segmented" role="group" aria-label="Transcript format">
            <button
              type="button"
              data-view="pretty"
              aria-pressed=${this.viewMode==="pretty"?"true":"false"}
              @click=${()=>{this.viewMode="pretty"}}
            >
              Pretty
            </button>
            <button
              type="button"
              data-view="raw"
              aria-pressed=${this.viewMode==="raw"?"true":"false"}
              @click=${()=>{this.viewMode="raw",this.cursor=void 0}}
            >
              Raw
            </button>
          </div>
          <button
            type="button"
            class="tx-btn tx-copy"
            @click=${()=>void this.copyLog(e,s)}
          >
            ${this.copied?"Copied":"Copy"}
          </button>
        </div>
      </div>

      ${this.viewMode==="raw"?o`<pre class="tx-raw" aria-label="Raw JSONL transcript">${p}</pre>`:o`
            <div class="subtoolbar">
              <div class="kinds" role="group" aria-label="Show kinds">
                ${ps.map(({kind:u,plural:f})=>{let m=e.records.filter(x=>x.kind===u).length;return m?o`<button
                        type="button"
                        class="kind-filter"
                        aria-pressed=${this.hiddenKinds.has(u)?"false":"true"}
                        @click=${()=>this.toggleKind(u)}
                      >
                        ${f} (${m})
                      </button>`:c})}
              </div>
              <div class="stepper" role="group" aria-label="Replay">
                ${n?o`
                      <button
                        type="button"
                        aria-disabled=${this.cursor===0?"true":c}
                        @click=${()=>this.step(this.cursor-1,t.length)}
                      >
                        Previous
                      </button>
                      <button
                        type="button"
                        class="step-next"
                        aria-disabled=${this.cursor===t.length-1?"true":c}
                        @click=${()=>this.step(this.cursor+1,t.length)}
                      >
                        Next
                      </button>
                      <button type="button" @click=${()=>this.cursor=void 0}>
                        Show all
                      </button>
                      <span class="step-status" role="status" aria-live="polite"
                        >Step ${this.cursor+1} of ${t.length}:
                        ${hs(a.kind).word}</span
                      >
                    `:o`<button
                      type="button"
                      aria-disabled=${t.length===0?"true":c}
                      @click=${()=>void this.begin(t.length)}
                    >
                      Step through
                    </button>`}
              </div>
            </div>
            ${t.length===0?o`<p class="transcript-empty">
                  ${this.searchQuery.trim()?`No records matching "${this.searchQuery.trim()}".`:"No records match the active filter."}
                </p>`:o`<ol
                  class="records"
                  aria-label="Transcript"
                  tabindex=${n?"0":c}
                  @keydown=${u=>this.onKey(u,t.length)}
                >
                  ${s.map(u=>{let f=l>1&&u.attempt!==h;h=u.attempt;let m=l>1||u.attempt>1,x=!!(a&&a.i===u.i),k=Il(u)?this.renderToolRecord(u,m,x):Mt(u)==="thinking"?this.renderThinkingRecord(u,m,x):this.renderStandardRecord(u,m,x);return f?o`<li class="attempt-divider" role="presentation">
                            <span>Attempt ${u.attempt}</span>
                          </li>
                          ${k}`:k})}
                </ol>`}
          `}
    `}};g([w({attribute:!1})],_e.prototype,"state",2),g([w({type:String})],_e.prototype,"runId",2),g([w({type:Boolean})],_e.prototype,"showLocalLogAction",2),g([v()],_e.prototype,"category",2),g([v()],_e.prototype,"hiddenKinds",2),g([v()],_e.prototype,"searchQuery",2),g([v()],_e.prototype,"viewMode",2),g([v()],_e.prototype,"copied",2),g([v()],_e.prototype,"cursor",2);customElements.get("escurel-run-transcript")||customElements.define("escurel-run-transcript",_e);function gs(r){if(r<1024)return`${r} B`;let i=e=>String(Math.round(e*10)/10);return r<1024*1024?`${i(r/1024)} KB`:`${i(r/(1024*1024))} MB`}function fs(r){if(r<1)return"< 1 ms";if(r<1e3)return`${Math.round(r)} ms`;let i=r/1e3;if(i<60)return`${Math.round(i*10)/10} s`;let e=Math.round(i);return`${Math.floor(e/60)} min ${e%60} s`}var Tl={list_inbox:"Read the inbox",list_events:"Read events",list_instances:"Looked up records",list_skills:"Read the skills",query_instance:"Queried records",expand:"Opened a page",read_page:"Read a page",search:"Searched",resolve:"Followed a link",neighbours:"Looked at related pages",create_draft:"Proposed a change",update_page:"Changed a page",capture_event:"Filed an event",assign_event:"Handed an event on",apply_op:"Edited a page",close_session:"Saved its edits",report_progress:"Reported progress"};function El(r){let i=Tl[r];if(i)return i;let e=r.replace(/[_-]+/g," ").trim();return e?e.charAt(0).toUpperCase()+e.slice(1):"Tool call"}var Cl="The gateway records the size and timing of each call, not its arguments or its result.",Ml="Open a step to see what it asked and what came back. Both are shortened, and credentials are removed.";function bs(r){return r.some(i=>i.argsSummary||i.resultSummary)?Ml:Cl}function Pt(r){if(!r)return"";try{return JSON.stringify(JSON.parse(r),null,2)}catch{return r}}function ms(r){if(r<=0)return"0";if(r<1e3)return`${Math.round(r)} ms`;if(r<6e4)return`${Math.round(r/100)/10} s`;let i=Math.round(r/1e3),e=Math.floor(i/60),t=i%60;return t===0?`${e} min`:`${e} min ${t} s`}var Pl=1e4,Al=1,Dl=90,vs=[1,2,5,10,20,50,100,200,500,1e3,2e3,5e3,1e4,15e3,3e4,6e4,12e4,3e5,6e5,18e5,36e5],Ll=1e4,Fl=5;function ni(r){let i=r.map(e=>ne(e.at)?.getTime());if(!(r.length===0||i.some(e=>e===void 0)))return i}function si(r){return r.length>1&&r.every(i=>i===r[0])}function xs(r,i,e){let t=Math.min(...r),n=ne(e)?.getTime();if(n===void 0||n>=t)return t;let s=Math.max(...i.map((l,d)=>r[d]+l.durationMs));return t-n>Math.max(Ll,(s-t)*Fl)?t:n}function ys(r,i){let e=ni(r);if(!e||si(e))return;let t=xs(e,r,i),n=Math.max(...r.map((s,a)=>e[a]+s.durationMs));return{zero:t,totalMs:Math.max(n-t,1)}}function ks(r){let i=ni(r);return i&&si(i)?`All ${r.length} steps ran within the same second.`:void 0}function ws(r,i){let e=ys(r,i);if(!e)return;let t=vs.find(s=>e.totalMs/s<=5)??vs.at(-1),n=[];for(let s=0;s<=e.totalMs;s+=t){let a=s/e.totalMs*100;a<=Dl&&n.push({percent:a,label:ms(s)})}return{totalMs:e.totalMs,ticks:n,endLabel:ms(e.totalMs)}}function $s(r,i){let e=ni(r),t=ne(i)?.getTime(),n=t!==void 0&&e&&!si(e)?xs(e,r,i):t,s=r.reduce((d,p)=>Math.max(d,p.durationMs),0),a=ys(r,i),l=d=>a&&a.totalMs<Pl&&d>=1&&d%1e3!==0?`${Math.round(d)} ms`:fs(d);return r.map((d,p)=>{let h=ne(d.at)?.getTime(),u=d.status==="error"||d.status==="rejected",f=s>0?Math.round(d.durationMs/s*100):0,m=0,x=f;return a&&h!==void 0&&(x=Math.min(100,Math.max(d.durationMs/a.totalMs*100,Al)),m=Math.min((h-a.zero)/a.totalMs*100,100-x)),{seq:d.seq,ordinal:p+1,tool:d.tool,label:El(d.tool),outcome:d.status==="error"?"failed":d.status,failed:u,detail:d.errorCode??"",offset:n!==void 0&&h!==void 0?`+${l(Math.max(0,h-n))}`.replace("+< 1 ms","+0 ms"):"",duration:fs(d.durationMs),barPercent:f,leftPercent:m,widthPercent:x,sizes:`sent ${gs(d.bytes.request)} \xB7 received ${gs(d.bytes.response)}`,args:Pt(d.argsSummary),result:Pt(d.resultSummary)}})}var _s={ATTRIBUTE:1,CHILD:2,PROPERTY:3,BOOLEAN_ATTRIBUTE:4,EVENT:5,ELEMENT:6},Rs=r=>(...i)=>({_$litDirective$:r,values:i}),fr=class{constructor(i){}get _$AU(){return this._$AM._$AU}_$AT(i,e,t){this._$Ct=i,this._$AM=e,this._$Ci=t}_$AS(i,e){return this.update(i,e)}update(i,e){return this.render(...e)}};var oi=class extends fr{constructor(e){super(e);this.prev=new Map;if(e.type!==_s.ELEMENT)throw new Error("cspStyle() can only be used in element position (<div ${cspStyle(...)}>).")}render(e){return xr}update(e,[t]){let s=e.element.style,a=new Map;for(let[l,d]of Object.entries(t))d==null||d===""||a.set(l,String(d));for(let l of this.prev.keys())a.has(l)||s.removeProperty(l);for(let[l,d]of a)this.prev.get(l)!==d&&s.setProperty(l,d);return this.prev=a,xr}},Re=Rs(oi);var Bl=r=>r.slice(-6);function mr(r){let i=r.targetPageId?q(r.targetPageId):"";return{title:r.skill&&i?`${r.skill} on ${i}`:r.skill||`Run ${Bl(r.runId)}`,id:r.runId}}var zl=new Set(["processed","failed","dead_letter","cancelled"]);function Is(r,i){return r==="in_progress"&&zl.has(i)?"unfinished":r}var vr=r=>Math.round(r).toLocaleString("en-US");function Ss(r){let i=(e,t)=>`${e.toFixed(1).replace(/\.0$/,"")}${t}`;return r<1e3?String(Math.round(r)):r<1e6?i(r/1e3,"k"):i(r/1e6,"M")}function Ol(r){return r===0?"$0":r>=1?`$${r.toFixed(2)}`:`$${Number(r.toPrecision(2))}`}var Nl="cost unavailable";function Ts(r){let i=r.costUsd!==void 0?Ol(r.costUsd):Nl,e=r.model?`model ${r.model}`:void 0,t=`${vr(r.inputTokens)} input tokens`,n=`${vr(r.outputTokens)} output tokens`;return{text:[`${Ss(r.inputTokens)} in`,`${Ss(r.outputTokens)} out`,i].filter(Boolean).join(" \xB7 "),label:`Cost: ${[t,n,i,e].filter(Boolean).join(", ")}`,title:[`Input ${vr(r.inputTokens)} tokens`,`output ${vr(r.outputTokens)} tokens`,i,e].filter(Boolean).join(" \xB7 ")}}var Vl={completed:"\u2713",in_progress:"\u25D0",pending:"\u25CB",blocked:"!",unfinished:"\u25CC"},Hl=r=>{switch(Fn(r)){case"check":return Be();case"sync":return et();case"cross":return Bt();default:return Ze()}};function Wl(r){return r.disposition==="unconfirmed"?"Unconfirmed tool outcome":r.currentUnavailable?"Recorded outcome; current page or draft unavailable":r.branch?"Current base page unavailable":"Recorded outcome; the page was not named"}var me=class extends L{constructor(){super(...arguments);this.showLocalLogAction=!1;this.tab="details";this.steerText="";this.steerPending=!1;this.transcriptAsked=!1;this.loadingMore=!1;this.controlPending=!1}static{this.styles=[N,Ne,ce,B`
      :host {
        padding: 12px 20px 40px;
      }
      h1 {
        font-size: 1.5em;
        margin: 8px 0;
      }
      h2 {
        font-size: 1em;
        margin: 0 0 8px;
      }
      section {
        margin-top: 20px;
      }
      .skill-revision {
        overflow-wrap: anywhere;
      }
      header,
      .meta,
      .trace,
      .controls {
        display: flex;
        align-items: center;
        gap: 8px;
        flex-wrap: wrap;
      }
      .meta {
        color: var(--escurel-muted);
      }
      .controls {
        margin-left: auto;
      }
      .run-control {
        color: var(--vscode-button-secondaryForeground);
        background: var(--vscode-button-secondaryBackground);
        border: 1px solid var(--vscode-button-border, var(--vscode-contrastBorder, transparent));
        padding: 4px 10px;
        cursor: pointer;
      }
      .run-control:hover:not([aria-disabled='true']) {
        background: var(--vscode-button-secondaryHoverBackground);
      }
      .run-control.primary {
        color: var(--vscode-button-foreground);
        background: var(--vscode-button-background);
      }
      .run-control.primary:hover:not([aria-disabled='true']) {
        background: var(--vscode-button-hoverBackground);
      }
      .run-control:focus-visible {
        outline: 2px solid var(--vscode-focusBorder);
        outline-offset: 2px;
      }
      .run-control[aria-disabled='true'] {
        opacity: 0.55;
        cursor: not-allowed;
      }
      .control-hint {
        flex-basis: 100%;
        margin: 0;
        text-align: right;
        font-size: 0.9em;
        color: var(--escurel-muted);
      }
      /* An outlined chip on the page's own background: the badge fill made green text about 2.5:1 in
         light themes. The colour is mixed with the foreground so it stays legible in every theme, and
         an icon (a shape per state) says it without colour. */
      .status-chip {
        display: inline-flex;
        align-items: center;
        gap: 4px;
        background: transparent;
        border: 1px solid currentColor;
        color: color-mix(in srgb, var(--escurel-run) 60%, var(--vscode-foreground));
      }
      .status-chip.failed {
        color: color-mix(in srgb, var(--escurel-run-failed) 70%, var(--vscode-foreground));
      }
      .status-chip.neutral {
        color: var(--vscode-foreground);
      }
      .copy-run {
        background: none;
        border: 0;
        padding: 0;
        font: inherit;
        cursor: pointer;
        color: var(--vscode-textLink-foreground);
        text-decoration: underline;
      }
      .copy-run:focus-visible {
        outline: 1px solid var(--vscode-focusBorder);
        outline-offset: 2px;
      }
      .link,
      .jump,
      .copy-trace {
        /* Buttons that read as the links they are, not as boxed default buttons. */
        background: none;
        border: 0;
        padding: 0;
        font: inherit;
        cursor: pointer;
        color: var(--vscode-textLink-foreground);
        text-decoration: underline;
      }
      .link:focus-visible,
      .jump:focus-visible,
      .copy-trace:focus-visible {
        outline: 1px solid var(--vscode-focusBorder);
        outline-offset: 2px;
      }
      .link:hover,
      .jump:hover,
      .copy-trace:hover {
        color: var(--vscode-textLink-activeForeground);
      }
      .attempt,
      .plan-step,
      .tool-call {
        padding: 6px 0;
        border-bottom: 1px solid var(--escurel-border);
      }
      .tool-call summary {
        display: flex;
        flex-wrap: wrap;
        gap: 6px 10px;
        align-items: baseline;
        cursor: pointer;
      }
      .tool-call summary:focus-visible {
        outline: 1px solid var(--vscode-focusBorder);
        outline-offset: 2px;
      }
      .call-seq {
        min-width: 1.5em;
        opacity: 0.7;
      }
      .call-tool {
        font-weight: 600;
      }
      .call-duration,
      .call-offset {
        opacity: 0.8;
      }
      .call-bar {
        position: relative;
        flex: 1 1 100%;
        height: 6px;
        background: var(--escurel-border);
        border-radius: 2px;
      }
      .call-bar > span {
        position: absolute;
        top: 0;
        height: 100%;
        min-width: 4px;
        background: var(--vscode-progressBar-background, currentColor);
        border-radius: 2px;
      }
      .trace-same-time {
        margin: 4px 0 6px;
        color: var(--vscode-descriptionForeground);
        font-size: 12px;
      }
      .trace-axis {
        position: relative;
        height: 1.6em;
        margin: 0 0 2px;
        border-bottom: 1px solid var(--escurel-border);
        font-size: 0.8em;
        color: var(--escurel-muted);
      }
      .trace-axis .tick,
      .trace-axis .axis-end {
        position: absolute;
        bottom: 2px;
        white-space: nowrap;
        transform: translateX(-50%);
      }
      .trace-axis .tick.first {
        transform: none;
      }
      .trace-axis .tick::after {
        content: '';
        position: absolute;
        left: 50%;
        bottom: -3px;
        height: 3px;
        border-left: 1px solid var(--escurel-border);
      }
      .trace-axis .tick.first::after {
        left: 0;
      }
      .trace-axis .axis-end {
        right: 0;
        left: auto;
        transform: none;
      }
      .tool-call.failed .call-bar > span {
        background: var(--vscode-errorForeground);
      }
      .call-sizes {
        margin: 4px 0 0 1.5em;
        opacity: 0.8;
      }
      .call-detail {
        margin: 6px 0 2px 1.5em;
      }
      .call-detail-label {
        color: var(--escurel-muted);
        font-size: 0.85em;
        margin-top: 4px;
      }
      .call-detail-text {
        margin: 2px 0 0;
        padding: 4px 8px;
        max-height: 14em;
        overflow: auto;
        white-space: pre-wrap;
        overflow-wrap: anywhere;
        font-family: var(--vscode-editor-font-family, monospace);
        font-size: 0.9em;
        background: var(--vscode-textCodeBlock-background);
        border-radius: 2px;
      }
      button.open-produced {
        margin: 4px 0;
      }
      .attempt-line {
        display: flex;
        flex-wrap: wrap;
        gap: 6px;
        align-items: baseline;
      }
      .attempt-error,
      .error,
      .call-error {
        color: var(--vscode-errorForeground);
      }
      .attempt-error {
        margin-top: 4px;
      }
      .plan-list {
        display: flex;
        flex-direction: column;
        gap: 6px;
      }
      .plan-step {
        display: flex;
        align-items: baseline;
        gap: 8px;
        padding: 7px 10px;
        border: 1px solid var(--escurel-border);
        border-radius: 6px;
        background: var(--vscode-editorWidget-background, rgba(15, 23, 42, 0.02));
      }
      .plan-step.blocked {
        color: var(--vscode-editorWarning-foreground);
        border-color: color-mix(in srgb, var(--vscode-editorWarning-foreground) 45%, var(--escurel-border));
        font-weight: 600;
      }
      .plan-step .glyph {
        width: 1.2em;
        text-align: center;
        flex-shrink: 0;
      }
      .plan-step .step-text {
        flex: 1;
        min-width: 0;
      }
      .plan-step .step-status {
        font-size: 0.8em;
        padding: 1px 7px;
        border-radius: 999px;
        border: 1px solid var(--escurel-border);
        color: var(--escurel-muted);
        white-space: nowrap;
        flex-shrink: 0;
      }
      .plan-step.blocked .step-status {
        color: inherit;
        border-color: currentColor;
      }
      .plan-step.unfinished {
        color: var(--escurel-muted);
      }
      .plan-note {
        margin-top: 10px;
        padding: 10px 14px;
        border-left: 3px solid var(--vscode-button-background, #0B4F4A);
        border-radius: 0 6px 6px 0;
        background: color-mix(in srgb, var(--vscode-button-background, #0B4F4A) 5%, transparent);
        line-height: 1.5;
      }
      .run-id {
        color: var(--escurel-muted);
        font-size: 0.8em;
        font-weight: normal;
      }
      .summary-card {
        padding: 14px 18px;
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        background: var(--vscode-editorWidget-background, #FFFFFF);
        line-height: 1.55;
      }
      .summary-card > :first-child,
      .plan-note > :first-child {
        margin-top: 0;
      }
      .summary-card > :last-child,
      .plan-note > :last-child {
        margin-bottom: 0;
      }
      .failure-banner {
        margin: 8px 0 0;
        padding: 8px 12px;
        border: 1px solid var(--vscode-errorForeground);
        border-left-width: 4px;
        border-radius: 2px;
        overflow-wrap: anywhere;
      }
      .failure-banner strong {
        color: var(--vscode-errorForeground);
      }
      .timeline-note {
        margin: 0 0 4px;
        font-size: 0.85em;
        color: var(--escurel-muted);
      }
      .status-message {
        padding: 24px 0;
      }
      .cost-chip {
        background: transparent;
        border: 1px solid var(--escurel-border);
        color: var(--vscode-foreground);
        font-variant-numeric: tabular-nums;
      }
      .tabs {
        display: flex;
        gap: 2px;
        margin-top: 20px;
        border-bottom: 1px solid var(--escurel-border);
      }
      .tabs [role='tab'] {
        font: inherit;
        background: none;
        color: var(--escurel-muted);
        border: 0;
        border-bottom: 2px solid transparent;
        padding: 4px 12px;
        cursor: pointer;
      }
      .tabs [role='tab'][aria-selected='true'] {
        color: var(--vscode-foreground);
        border-bottom-color: var(--vscode-focusBorder);
      }
      .tabs [role='tab']:focus-visible {
        outline: 2px solid var(--vscode-focusBorder);
        outline-offset: -2px;
      }
      [role='tabpanel'] {
        padding-top: 4px;
      }
      [role='tabpanel'] > section:first-child {
        margin-top: 12px;
      }
      .steer {
        margin-top: 16px;
        padding: 8px 12px;
        border: 1px solid var(--escurel-border);
        border-left: 4px solid var(--escurel-run);
        border-radius: 2px;
      }
      .steer label {
        display: block;
        font-weight: 600;
        margin-bottom: 4px;
      }
      .steer-hint,
      .steer-unknown,
      .steer-unavailable,
      .steer-count {
        margin: 2px 0;
        color: var(--escurel-muted);
        font-size: 0.9em;
      }
      .steer textarea {
        box-sizing: border-box;
        width: 100%;
        min-height: 3.5em;
        font: inherit;
        color: var(--vscode-input-foreground);
        background: var(--vscode-input-background);
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        padding: 4px 6px;
        resize: vertical;
      }
      .steer textarea:focus-visible {
        outline: 1px solid var(--vscode-focusBorder);
      }
      .steer textarea[aria-invalid='true'] {
        border-color: var(--vscode-inputValidation-errorBorder, var(--vscode-errorForeground));
      }
      .steer-row {
        display: flex;
        align-items: center;
        gap: 8px;
        flex-wrap: wrap;
        margin-top: 4px;
      }
      .steer-send {
        color: var(--vscode-button-foreground);
        background: var(--vscode-button-background);
        border: 1px solid var(--vscode-button-border, transparent);
        padding: 4px 10px;
        cursor: pointer;
      }
      .steer-send:hover:not([aria-disabled='true']) {
        background: var(--vscode-button-hoverBackground);
      }
      .steer-send:focus-visible {
        outline: 2px solid var(--vscode-focusBorder);
        outline-offset: 2px;
      }
      .steer-send[aria-disabled='true'] {
        opacity: 0.55;
        cursor: not-allowed;
      }
      .steer-problem,
      .steer-reply.failed {
        color: var(--vscode-errorForeground);
      }
      .injection {
        padding: 6px 0;
        border-bottom: 1px solid var(--escurel-border);
      }
      .injection-meta {
        color: var(--escurel-muted);
        font-size: 0.9em;
      }
      .injection-text {
        margin: 2px 0 0;
        white-space: pre-wrap;
        overflow-wrap: anywhere;
        font: inherit;
      }
      .reconnect,
      .load-more {
        color: var(--vscode-button-foreground);
        background: var(--vscode-button-background);
      }
      .reconnect:hover,
      .load-more:hover {
        background: var(--vscode-button-hoverBackground);
      }
    `]}willUpdate(e){if(e.has("view")){this.loadingMore=!1,this.confirming=void 0,this.releaseControls();let t=this.view?.runId;t&&t!==this.lastRunId&&(this.lastRunId=t,this.transcriptAsked=!1),this.transcriptAsked&&this.transcript?.status==="pending"&&this.view&&this.view.status!=="running"&&this.send({type:"load-transcript"})}e.has("steerReply")&&this.steerReply&&(this.steerPending=!1,this.steerReply.sent&&(this.steerText=""))}retryTranscript(){this.transcriptAsked=!0,this.transcript={status:"loading"},this.send({type:"load-transcript"})}openTab(e,t=!1){this.tab=e,e==="transcript"&&!this.transcriptAsked&&(this.transcriptAsked=!0,this.transcript={status:"loading"},this.send({type:"load-transcript"})),t&&this.updateComplete.then(()=>this.renderRoot.querySelector(`#tab-${e}`)?.focus())}onTabKey(e){let t=e.key==="ArrowRight"||e.key==="ArrowLeft"?this.tab==="details"?"transcript":"details":e.key==="Home"?"details":e.key==="End"?"transcript":void 0;t&&(e.preventDefault(),this.openTab(t,!0))}sendSteer(){if(this.steerPending)return;let e=kt(this.steerText);this.steerProblem=e,!e&&(this.steerPending=!0,this.steerReply=void 0,this.send({type:"steer",text:this.steerText}))}heldBySection(e){let t=e.heldBy;if(!t)return c;let n=Wr(t.until);return o`<div data-testid="run-held-by">
      Taken by
      ${t.runtime===void 0?"a runtime (an admin sees which)":t.pageId?o`runtime
                <button
                  class="link"
                  title=${`Open ${t.pageId}`}
                  @click=${()=>this.send({type:"open-page",pageId:t.pageId})}
                >
                  ${t.runtime}
                </button>`:o`runtime ${t.runtime}`}
      ${n?o`· lease until ${n}`:c}
    </div>`}steerSection(e){let t=e.steer;if(!t||e.status!=="running")return c;if(!t.available)return o`<section class="steer" aria-label="Steer this run">
        <p class="steer-unavailable">${t.reason}</p>
      </section>`;let n=new TextEncoder().encode(this.steerText).length;return o`<section class="steer" aria-label="Steer this run">
      <label for="steer-text">Steer this run</label>
      <p class="steer-hint" id="steer-hint">
        The agent reads your message as its next turn, without starting over. Ctrl+Enter sends.
      </p>
      ${t.hint?o`<p class="steer-unknown">${t.hint}</p>`:c}
      <textarea
        id="steer-text"
        class="steer-text"
        aria-label="Message for the running agent"
        aria-describedby="steer-hint${this.steerProblem?" steer-problem":""}"
        aria-invalid=${this.steerProblem?"true":c}
        .value=${this.steerText}
        @input=${s=>{this.steerText=s.target.value,this.steerProblem&&(this.steerProblem=kt(this.steerText))}}
        @keydown=${s=>{s.key==="Enter"&&(s.ctrlKey||s.metaKey)&&(s.preventDefault(),this.sendSteer())}}
      ></textarea>
      <div class="steer-row">
        <button
          class="steer-send"
          aria-disabled=${this.steerPending?"true":c}
          @click=${()=>this.sendSteer()}
        >
          ${this.steerPending?"Sending\u2026":"Send to the agent"}
        </button>
        <span class="steer-count"
          >${n.toLocaleString("en-US")} / ${Pr.toLocaleString("en-US")}
          bytes</span
        >
        ${this.steerProblem?o`<span class="steer-problem" id="steer-problem" role="alert"
                >${this.steerProblem}</span
              >`:this.steerReply?o`<span
                  class="steer-reply ${this.steerReply.sent?"":"failed"}"
                  role=${this.steerReply.sent?"status":"alert"}
                  >${this.steerReply.message}</span
                >`:c}
      </div>
    </section>`}injectionsSection(e){return e.injections?.length?o`<section aria-label="Messages sent to the run">
      <h2>Messages sent to the run</h2>
      ${e.injections.map(t=>o`<div class="injection">
            <div class="injection-meta">
              #${t.n}${t.requestedBy?o` · from ${t.requestedBy}`:c}${t.at?o` · ${de(t.at)}`:c}
            </div>
            <pre class="injection-text">${t.text}</pre>
          </div>`)}
    </section>`:c}disconnectedCallback(){clearTimeout(this.pendingTimer),super.disconnectedCallback()}releaseControls(){clearTimeout(this.pendingTimer),this.controlPending=!1}axis(e){let t=ws(e.calls,e.startedAt);if(!t){let n=ks(e.calls);return n?o`<p class="trace-same-time">${n}</p>`:c}return o`<div class="trace-axis" aria-hidden="true">
      ${t.ticks.map((n,s)=>o`<span class="tick ${s===0?"first":""}" ${Re({left:`${n.percent}%`})}
            >${n.label}</span
          >`)}
      <span class="axis-end">${t.endLabel}</span>
    </div>`}onControl(e,t){if(!(!t.enabled||this.controlPending)){if(Ve(t.action)&&this.confirming!==t.action){this.confirming=t.action;return}this.confirming=void 0,this.controlPending=!0,clearTimeout(this.pendingTimer),this.pendingTimer=setTimeout(()=>this.releaseControls(),5e3),t.action==="fix-skill"&&e.skill?this.send({type:"view-skill",skill:e.skill}):this.send({type:"run-control",action:t.action,runId:e.runId})}}loadMore(e){this.loadingMore||(this.loadingMore=!0,this.requestUpdate(),this.send({type:"load-more-calls",after:e}))}send(e){this.dispatchEvent(new CustomEvent("escurel-message",{detail:e,bubbles:!0,composed:!0}))}controlHint(e){let t=(e.controls??[]).find(n=>!n.enabled&&n.disabledReason)?.disabledReason;return t?o`<p class="control-hint" id="control-hint">${t}</p>`:c}render(){if(this.error)return o`
        <div class="status-message error" role="alert">
          ${this.error.message}
          ${this.error.canReconnect?o`<button class="reconnect" @click=${()=>this.send({type:"refresh"})}>
                  Reconnect
                </button>`:o`<span>Close this panel and open the run again.</span>`}
        </div>
      `;let e=this.view;return e?o`
      <header>
        <h1>${mr(e).title}</h1>
        <span class="chip status-chip ${e.tone}"
          >${Hl(e.status)}${Ie(e.status)}</span
        >
        ${e.usage?(()=>{let t=Ts(e.usage);return o`<span
                  class="chip cost-chip"
                  aria-label=${t.label}
                  title=${t.title}
                  >${t.text}</span
                >`})():c}
        ${(e.controls??[]).length>0?o`<div class="controls" role="group" aria-label="Run controls">
                ${(e.controls??[]).map(t=>o`
                    <button
                      class="run-control ${t.action==="approve"?"primary":""}"
                      aria-disabled=${!t.enabled||this.controlPending?"true":c}
                      title=${t.disabledReason??t.hint??""}
                      aria-describedby=${!t.enabled&&t.disabledReason?"control-hint":c}
                      @click=${()=>this.onControl(e,t)}
                    >
                      ${t.label}
                    </button>
                  `)}
              </div>`:c}
        ${this.controlHint(e)}
        ${this.confirming&&Ve(this.confirming)?Te(Ve(this.confirming),()=>{let t=(e.controls??[]).find(n=>n.action===this.confirming);t&&this.onControl(e,t)},()=>this.confirming=void 0):c}
      </header>
      ${e.failure?o`<div class="failure-banner" role="alert">
              <strong>${e.status==="dead_letter"?"Gave up:":"Failed:"}</strong>
              ${e.failure}
            </div>`:c}
      <div class="meta">
        <span data-testid="run-runner-meta" title=${e.runnerId??""}>${An(e)}</span>
        ${e.skill?o`<button
                class="jump view-skill"
                @click=${()=>this.send({type:"view-skill",skill:e.skill})}
              >
                View skill: ${e.skill}
              </button>`:c}
        <button
          class="jump open-thread"
          @click=${()=>this.send({type:"open-thread",rootEventId:""})}
        >
          Open thread
        </button>
        <button
          class="copy-run"
          title=${e.runId}
          @click=${()=>this.send({type:"copy-run-id"})}
        >
          Copy run id
        </button>
      </div>
      <section class="skill-revision" aria-label="Skill used">
        <strong>Skill used</strong>
        ${e.skillRevision?o`<p>
                ${e.skillRevision.pageId} ·
                ${e.skillRevision.version??"Version unavailable"}<br />SHA-256:
                ${e.skillRevision.sha256}
              </p>`:c}
        ${e.skillChanged?o`<p>Skill has changed since this run.</p>`:c}
        ${e.skillRevisionUnavailable?o`<p>${e.skillRevisionUnavailable}</p>`:e.skillRevision?c:o`<p class="muted">Skill version was not recorded for this run.</p>`}
        ${e.skillImprovement?.available?o`<button class="jump propose-improvement" @click=${()=>this.send({type:"propose-skill-improvement"})}>Propose skill improvement</button>`:e.skillImprovement?o`<p>${e.skillImprovement.reason}</p>`:c}
      </section>
      ${e.traceId?o`<div class="trace">
              Trace id ${e.traceId}
              <button
                class="copy-trace"
                title=${e.traceId}
                @click=${()=>this.send({type:"copy-trace-id",traceId:e.traceId})}
              >
                Copy trace id
              </button>
            </div>`:c}
      ${e.targetPageId?o`<div>
              Worked on
              <button
                class="link"
                title=${`Open ${e.targetPageId}`}
                @click=${()=>this.send({type:"open-page",pageId:e.targetPageId})}
              >
                ${q(e.targetPageId)}
              </button>
            </div>`:c}
      ${this.heldBySection(e)}
      ${e.producedPageId?o`<div>
              <button
                class="link open-produced"
                @click=${()=>this.send({type:"open-produced"})}
              >
                Open what this run produced
              </button>
            </div>`:c}
      ${this.outputsSection(e)} ${this.steerSection(e)}
      <div
        class="tabs"
        role="tablist"
        aria-label="Run"
        @keydown=${t=>this.onTabKey(t)}
      >
        ${["details","transcript"].map(t=>o`<button
              role="tab"
              id="tab-${t}"
              aria-controls="panel-${t}"
              aria-selected=${this.tab===t?"true":"false"}
              tabindex=${this.tab===t?"0":"-1"}
              @click=${()=>this.openTab(t)}
            >
              ${t==="details"?"Details":"Transcript"}
            </button>`)}
      </div>
      ${this.tab==="transcript"?o`<div role="tabpanel" id="panel-transcript" aria-labelledby="tab-transcript">
              <escurel-run-transcript
                .state=${this.transcript}
                .runId=${e.runId}
                .showLocalLogAction=${this.showLocalLogAction}
                @escurel-transcript-retry=${()=>this.retryTranscript()}
              ></escurel-run-transcript>
            </div>`:this.detailsPanel(e)}
    `:o`<div class="status-message" role="status">Loading run…</div>`}outputsSection(e){let t=new Set,n=[...e.calls].reverse().filter(p=>{let h=p.output;return h?!h.draftId||h.disposition==="unconfirmed"?!0:t.has(h.draftId)?!1:(t.add(h.draftId),!0):!1}).reverse(),s=n.filter(p=>p.output?.disposition==="committed").length,a=n.filter(p=>p.output?.disposition==="proposed"&&!p.output.currentUnavailable).length,l=n.filter(p=>p.output?.disposition==="discarded").length,d=n.filter(p=>p.output?.disposition==="unconfirmed").length;return e.status.trim().toLowerCase()==="planned"&&n.length===0?c:o`<section class="outputs" aria-label="Outputs">
      <h2>Outputs</h2>
      <p>
        ${n.length?o`Recorded: ${s} committed ${s===1?"change":"changes"};
              ${a} ${a===1?"draft":"drafts"} awaiting review; ${l}
              discarded; ${d} unconfirmed`:"No recorded outputs \u2014 outcome unknown"}
      </p>
      ${n.map(p=>o`<div>
            ${p.output.disposition} ·
            ${p.output.draftId||(p.output.branch?p.output.basePageId:p.output.pageId)?o`<button
                    class="link output-link"
                    @click=${()=>this.send({type:"open-output",seq:p.seq})}
                  >
                    ${p.output.draftId?"Review":p.output.branch?"Open current base page":"Open current page"}
                    ${q((p.output.branch?p.output.basePageId:p.output.pageId)??p.output.draftId)}
                  </button>`:Wl(p.output)}
            ${p.output.branch?o`<span>Overlay: ${p.output.pageId} (${p.output.branch})</span>`:c}
            ${p.output.version?o`<span> @ ${p.output.version}</span>`:c}
          </div>`)}
      <p>
        Coverage is partial: missing or expired records mean unknown, never no changes.
        ${e.nextAfter!==null?"More call pages remain; load more in Details.":""}
        Cancellation does not undo committed changes.
      </p>
      <p>
        Use Review for drafts or open the page to prepare a correction. An automatic correction is
        unavailable without the original base and exact proposed content.
      </p>
    </section>`}detailsPanel(e){return o`<div role="tabpanel" id="panel-details" aria-labelledby="tab-details">
      ${e.summary?o`<section aria-label="Summary">
              <h2>${e.status==="planned"?"Plan Summary":"Summary"}</h2>
              <div class="md summary-card">${ee(e.summary)}</div>
            </section>`:c}
      <section aria-label="Plan">
        <h2>Plan</h2>
        ${e.plan.length?o`<div class="plan-list">
                ${e.plan.map(t=>{let n=Is(t.status,e.status);return o`
                    <div class="plan-step ${n}">
                      <span class="glyph" aria-hidden="true">${Vl[n]}</span
                      ><span class="step-text">${t.step}</span
                      ><span class="step-status"
                        >${n==="unfinished"?"not finished":n.replace("_"," ")}</span
                      >
                    </div>
                  `})}
              </div>`:o`<p class="muted">${Ln(e.status)}</p>`}
        ${e.planNote?o`<div class="md plan-note">${ee(e.planNote)}</div>`:c}
      </section>
      <section aria-label="What the agent did">
        <h2>What the agent did</h2>
        ${e.calls.length?o`<p class="timeline-note">
                Each bar shows when a step ran and how long it took. ${bs(e.calls)}
              </p>`:c}
        ${this.axis(e)}
        ${e.calls.length?$s(e.calls,e.startedAt).map(t=>o`
                  <details class="tool-call ${t.failed?"failed":""}">
                    <summary>
                      <span class="call-seq" title=${`Gateway record #${t.seq}`}>${t.ordinal}</span>
                      <span class="call-tool" title=${t.tool}>${t.label}</span>
                      <span class="call-outcome ${t.failed?"call-error":""}"
                        >${t.failed?"\u2715 ":"\u2713 "}${t.outcome}${t.detail?o` · ${t.detail}`:c}</span
                      >
                      <span class="call-duration">${t.duration}</span>
                      ${t.offset?o`<span class="call-offset">${t.offset}</span>`:c}
                      <span class="call-bar" aria-hidden="true"
                        ><span ${Re({left:`${t.leftPercent}%`,width:`${t.widthPercent}%`})}></span
                      ></span>
                    </summary>
                    <div class="call-sizes">${t.sizes}</div>
                    ${t.args||t.result?o`<div class="call-detail">
                            ${t.args?o`<div class="call-detail-label">Asked</div>
                                    <pre class="call-detail-text">${t.args}</pre>`:c}
                            ${t.result?o`<div class="call-detail-label">
                                      ${t.failed?"Failed with":"Got back"}
                                    </div>
                                    <pre class="call-detail-text">${t.result}</pre>`:c}
                          </div>`:c}
                  </details>
                `):e.toolCallCount&&e.toolCallCount>0?o`<p class="calls-unavailable">
                  The agent made ${e.toolCallCount} calls; the details are not available for this
                  run
                </p>`:o`<p class="muted">The agent has not reported any steps.</p>`}
        ${typeof e.nextAfter=="number"?o`<button class="load-more" ?disabled=${this.loadingMore} @click=${()=>this.loadMore(e.nextAfter)}>Load more</button>`:c}
      </section>
      ${this.injectionsSection(e)}
      <section aria-label="Attempts">
        <h2>Attempts</h2>
        ${e.attempts.length?e.attempts.map(t=>o`
                  <div class="attempt">
                    <div class="attempt-line">
                      <strong>#${t.n}</strong
                      ><span
                        >${de(t.startedAt)||"\u2014"} →
                        ${de(t.endedAt)||"\u2014"}</span
                      ><span>· ${ar(t.startedAt,t.endedAt)||"\u2014"}</span
                      ><span>· ${t.outcome}</span>
                    </div>
                    ${t.error?o`<div class="attempt-error">${t.error}</div>`:c}
                  </div>
                `):o`<p class="muted">${Dn(e.status)}</p>`}
      </section>
    </div>`}};g([w({attribute:!1})],me.prototype,"view",2),g([w({attribute:!1})],me.prototype,"error",2),g([w({attribute:!1})],me.prototype,"transcript",2),g([w({attribute:!1})],me.prototype,"steerReply",2),g([w({type:Boolean})],me.prototype,"showLocalLogAction",2),g([v()],me.prototype,"tab",2),g([v()],me.prototype,"steerText",2),g([v()],me.prototype,"steerProblem",2),g([v()],me.prototype,"steerPending",2),g([v()],me.prototype,"controlPending",2),g([v()],me.prototype,"confirming",2);customElements.define("escurel-run-detail",me);var ql={event:we`<path d="M9 1.5 3.5 9H8l-1 5.5L12.5 7H8z" />`,cascade:we`<path d="M3 2.5v4.5a2.5 2.5 0 0 0 2.5 2.5H12" /><path d="m9.5 7 2.5 2.5-2.5 2.5" />`,run:we`<circle cx="8" cy="8" r="6" /><path d="M6.8 5.6v4.8L10.6 8z" />`,changeset:we`<circle cx="4.5" cy="3.5" r="1.5" /><circle cx="4.5" cy="12.5" r="1.5" /><circle cx="11.5" cy="12.5" r="1.5" /><path d="M4.5 5v6M11.5 11V6.5A2 2 0 0 0 9.5 4.5H7.5" />`,page:we`<path d="M4 1.5h5l3 3v10H4z" /><path d="M9 1.5v3h3M6 8h4M6 10.5h4" />`};function Es(r){return we`<svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">${ql[r]}</svg>`}function Cs(){return we`<svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false"><circle cx="8" cy="5" r="2.6" /><path d="M2.8 14c.6-3 2.7-4.4 5.2-4.4s4.6 1.4 5.2 4.4" /></svg>`}var sg=.4,og=2.5;function Ms(r){return Math.min(2.5,Math.max(.4,r))}function ai(r,i,e){let t=Ms(e);if(r.zoom===0)return{x:r.x,y:r.y,zoom:t};let n=t/r.zoom;return{x:i.x-(i.x-r.x)*n,y:i.y-(i.y-r.y)*n,zoom:t}}function Ps(r,i,e=0,t=2.5){if(r.width<=0||r.height<=0||i.width<=0||i.height<=0)return{x:0,y:0,zoom:1};let n=Math.max(1,i.width-e*2),s=Math.max(1,i.height-e*2),a=n/r.width,l=s/r.height,d=Math.min(t,Ms(Math.min(a,l))),p=r.width*d,h=r.height*d;return{x:(i.width-p)/2,y:(i.height-h)/2,zoom:d}}function As(r,i,e,t=0){let n=i.x*r.zoom+r.x,s=(i.x+i.width)*r.zoom+r.x,a=i.y*r.zoom+r.y,l=(i.y+i.height)*r.zoom+r.y,d=t,p=e.width-t,h=t,u=e.height-t,f=r.x,m=r.y;return n<d?f=r.x+(d-n):s>p&&(f=r.x-(s-p)),a<h?m=r.y+(h-a):l>u&&(m=r.y-(l-u)),{x:f,y:m,zoom:r.zoom}}function Ds(r,i){let e;r.kind==="run"?e="run":r.kind==="changeset"?e="changeset":r.kind==="draft"?e="page":e=r.id===i?"event":"cascade";let t=e==="page"?r.skill:e==="run"&&r.pageId?`on ${q(r.pageId,r.skill)}`:void 0;return{type:e,label:e,icon:e,accent:e,...t?{qualifier:t}:{}}}var jl=new Set(["promoted","discarded"]);function Ls(r,i,e){if(r==="changeset"&&i==="open")return{reason:"review",text:"Review changes"};if(r==="draft"&&i==="open"&&!e)return{reason:"review",text:"Review changes"};if(r==="run"){if(i==="planned")return{reason:"approve-plan",text:"Approve the plan"};if(i==="failed")return{reason:"failed",text:"Run failed"};if(i==="dead_letter")return{reason:"failed",text:"Run dead-lettered"};if(i==="awaiting_human")return{reason:"ask-human",text:"Waiting for your answer"}}}function Fs(r,i){return i===null?"normal":r==="event"?i==="processed"?"compact":"normal":r==="run"?i==="processed"||i==="cancelled"?"compact":"normal":jl.has(i)?"compact":"normal"}function At(r){switch(r){case"processed":return{text:"done",icon:"check"};case"promoted":return{text:"applied",icon:"check"};case"approved":return{text:"approved",icon:"check"};case"inbox":return{text:"waiting",icon:"clock"};case"open":return{text:"open",icon:"clock"};case"planned":return{text:"plan ready",icon:"clock"};case"running":return{text:"running",icon:"sync"};case"failed":return{text:"failed",icon:"cross"};case"dead_letter":return{text:"gave up",icon:"cross"};case"cancelled":return{text:"cancelled",icon:"cross"};case"discarded":return{text:"discarded",icon:"cross"};default:return{text:r.replaceAll("_"," "),icon:"none"}}}function Bs(r){switch(r){case"processed":case"promoted":case"approved":return"ok";case"failed":case"dead_letter":case"cancelled":case"discarded":return"bad";case"inbox":case"open":case"planned":case"running":return"wait";default:return"neutral"}}var zs=r=>r<.85;function Ul(r){let i=r.lanes.map(t=>t.y).sort((t,n)=>t-n),e=t=>{let n=0;return i.forEach((s,a)=>{t.y+t.height/2>=s&&(n=a)}),n};return r.nodes.filter(t=>!t.hidden).map(t=>({n:t,lane:e(t)})).sort((t,n)=>t.lane-n.lane||t.n.x-n.n.x||t.n.y-n.n.y).map(t=>t.n)}function Os(r,i){let e=Ul(i);if(e.length===0)return;let t=new Map(r.nodes.map(a=>[a.id,a])),n=e.find(a=>t.get(a.id)?.needsYou);return n?n.id:(e.find(a=>a.id===r.rootEventId)??e[0])?.id}var di=(r,i,e)=>Math.min(e,Math.max(i,r)),li=24;function Ns(r,i,e){let{width:t,height:n}=r.bounds,s=t>e.width,a=e.height>0&&n>e.height,l=i?r.nodes.find(u=>u.id===i):void 0;if(!l||!s&&!a)return{x:0,y:0,zoom:1};let d=0;if(s){let u=r.nodes.filter(k=>!k.hidden&&k.x<l.x).reduce((k,y)=>k===void 0||y.x>k?y.x:k,void 0),f=l.x-li,m=u!==void 0?u-li:void 0,x=m!==void 0&&l.x+l.width+li-m<=e.width;d=di(-(x?m:f),e.width-t,0)}let p=l.y+l.height/2,h=a?di(e.height/2-p,e.height-n,0):0;return{x:d,y:h,zoom:1}}function Vs(r,i,e){let t=(n,s,a)=>{let l=n*r.zoom;if(s<=0||l<=s)return;let d=s/l;return{size:d,pos:di(-a/l,0,1-d)}};return{h:t(i.width,e.width,r.x),v:t(i.height,e.height,r.y)}}function Hs(r,i,e){if(e<=0)return 0;let t=new Set(r.nodes.filter(s=>!s.hidden).map(s=>s.x)),n=0;for(let s of t)s*i.zoom+i.x>=e&&(n+=1);return n}var Ql=40,ve=class extends L{constructor(){super(...arguments);this.clock=()=>new Date;this.focusedNodeId="";this.selectedNodeId="";this.hoveredNodeId="";this.viewport={x:0,y:0,zoom:1};this.isPanning=!1;this.firstViewApplied=!1;this.areaSize={width:0,height:0};this.panStart={x:0,y:0};this.viewportStart={x:0,y:0}}static{this.styles=[N,B`
      :host {
        display: flex;
        flex-direction: column;
        width: 100%;
        height: 100%;
        overflow: hidden;
        position: relative;
        background: var(--vscode-editor-background);
      }
      .toolbar {
        display: flex;
        align-items: center;
        gap: 8px;
        padding: 6px 12px;
        background: var(--vscode-editorWidget-background, var(--vscode-editor-background));
        border-bottom: 1px solid var(--escurel-border);
        flex-shrink: 0;
        z-index: 10;
      }
      .toolbar button {
        background: var(--vscode-button-secondaryBackground);
        color: var(--vscode-button-secondaryForeground, var(--vscode-foreground));
        border: 1px solid var(--vscode-button-border, transparent);
        border-radius: 2px;
        padding: 3px 8px;
        font-size: 0.85em;
        cursor: pointer;
      }
      .toolbar button:focus-visible {
        outline: 1px solid var(--vscode-focusBorder);
        outline-offset: 1px;
      }
      .toolbar button:hover {
        background: var(
          --vscode-button-secondaryHoverBackground,
          var(--vscode-button-hoverBackground)
        );
      }
      .zoom-level {
        font-size: 0.85em;
        color: var(--escurel-muted);
        min-width: 44px;
        text-align: center;
      }
      .zoom-hint {
        font-size: 0.85em;
        color: var(--escurel-muted);
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        padding: 0 6px;
        text-transform: uppercase;
        letter-spacing: 0.04em;
      }
      /* The icon of a state chip: small, inline with the word, never taller than the chip. */
      .card .chip {
        display: inline-flex;
        align-items: center;
        gap: 3px;
        line-height: 1.5;
      }
      /* The fill of a badge (a strong teal in the calm theme) made every state look alike. A chip is an
         outline in the colour of what it says, mixed with the foreground so it stays readable on any
         card: finished is green, pending is amber, gone wrong is red. The icon and the word say it too. */
      .card .chip.state-ok,
      .card .chip.state-wait,
      .card .chip.state-bad,
      .card .chip.state-neutral {
        background: transparent;
        border: 1px solid currentColor;
      }
      .card .chip.state-ok {
        color: color-mix(in srgb, var(--vscode-charts-green) 60%, var(--vscode-foreground));
      }
      .card .chip.state-wait {
        color: color-mix(
          in srgb,
          var(--vscode-editorWarning-foreground, var(--vscode-charts-orange)) 70%,
          var(--vscode-foreground)
        );
      }
      .card .chip.state-bad {
        color: color-mix(in srgb, var(--vscode-errorForeground) 70%, var(--vscode-foreground));
      }
      .card .chip.state-neutral {
        color: var(--vscode-foreground);
      }
      .card .chip svg {
        flex: none;
        width: 10px;
        height: 10px;
      }
      /* More stages lie beyond the right edge: a fade and a chip that brings them in. */
      .edge-fade {
        position: absolute;
        top: 0;
        right: 0;
        bottom: 8px;
        width: 56px;
        z-index: 5;
        pointer-events: none;
        background: linear-gradient(to right, transparent, var(--vscode-editor-background));
      }
      button.edge-more {
        position: absolute;
        z-index: 7;
        right: 18px;
        bottom: 20px;
        padding: 4px 10px;
        font: inherit;
        font-size: 0.85em;
        color: var(--vscode-button-secondaryForeground);
        background: var(--vscode-button-secondaryBackground);
        border: 1px solid var(--vscode-button-border, var(--vscode-contrastBorder, transparent));
        border-radius: 11px;
        cursor: pointer;
      }
      button.edge-more:focus-visible {
        outline: 1px solid var(--vscode-focusBorder);
        outline-offset: 1px;
      }
      .scroll-track {
        position: absolute;
        z-index: 6;
        background: color-mix(
          in srgb,
          var(--vscode-scrollbarSlider-background, var(--escurel-muted)) 15%,
          transparent
        );
      }
      .scroll-track.h {
        left: 0;
        right: 0;
        bottom: 0;
        height: 8px;
      }
      .scroll-track.v {
        top: 0;
        right: 0;
        bottom: 0;
        width: 8px;
      }
      .scroll-thumb {
        box-sizing: border-box;
        position: absolute;
        background: var(--vscode-scrollbarSlider-background, var(--escurel-muted));
        border: 1px solid var(--vscode-contrastBorder, transparent);
        border-radius: 4px;
        cursor: grab;
      }
      .scroll-thumb:hover {
        background: var(--vscode-scrollbarSlider-hoverBackground, var(--escurel-muted));
      }
      .scroll-thumb.h {
        top: 0;
        bottom: 0;
      }
      .scroll-thumb.v {
        left: 0;
        right: 0;
      }
      /* Semantic zoom: below 85% a card keeps its icon, type word, title and state chip, and drops
         the body (subtitle, meta, reason, draft list, buttons). The words are COUNTER-SCALED: the
         canvas shrinks by --zoom, so their font is divided by it and they render at about 10.5px
         whatever the zoom. The box keeps its size, so wires and positions do not move; the full
         text stays in the tooltip and the accessible name. A title that does not fit is cut with an
         ellipsis, never over a neighbour. */
      .low-zoom .card,
      .low-zoom .card.compact {
        --lz: calc(10.5px / var(--zoom, 0.5));
        justify-content: center;
        gap: 0;
        padding-top: 0;
        padding-bottom: 0;
      }
      /* A row never shrinks: squeezed, it clipped its own text while its box still looked inside
         the card. Line height 1 lets two counter-scaled rows fit the smallest card at 40%. */
      .low-zoom .card > * {
        flex-shrink: 0;
      }
      .low-zoom .card .card-subtitle,
      .low-zoom .card .meta-lines,
      .low-zoom .card .needs-reason,
      .low-zoom .card .needs-text,
      .low-zoom .card .changeset-author,
      .low-zoom .card .draft-list,
      .low-zoom .card .gate-actions,
      .low-zoom .card .collapse-toggle {
        display: none;
      }
      .low-zoom .card .card-title,
      .low-zoom .card .type-label,
      .low-zoom .card .chip,
      .low-zoom .card .needs-badge {
        font-size: var(--lz);
        line-height: 1;
      }
      .low-zoom .card .type-icon svg {
        width: var(--lz);
        height: var(--lz);
      }
      .low-zoom .card .chip,
      .low-zoom .card .type-label {
        /* At counter-scaled size a word can be wider than the card: cut it, never spill over. */
        min-width: 0;
        flex: 0 1 auto;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }
      .low-zoom .card .chip {
        padding: 0 calc(var(--lz) * 0.5);
        border-width: 0;
      }
      /* The type word is what the colour and icon stand for, so it keeps its full width; the chip
         (whose full text is in the tooltip) gives way first. */
      .low-zoom .card .type-label {
        flex: 0 0 auto;
      }
      .low-zoom .card .chip {
        flex: 0 1 auto;
        min-width: 0;
      }
      .low-zoom .card .card-header,
      .low-zoom .card .type-line,
      .low-zoom .card .compact-line,
      .low-zoom .card .card-footer,
      .low-zoom .card .needs-row {
        flex-wrap: nowrap;
        margin: 0;
        line-height: 1;
        gap: calc(var(--lz) * 0.4);
        min-width: 0;
        overflow: hidden;
      }
      /* The canvas scales a 2px outline to 0.8px at 40%: the ring that says where the keyboard is
         counter-scales like the words, so it renders at about 2px at any zoom (Chrome floors an outline to whole pixels, hence 2.5). */
      .low-zoom .card:focus-visible {
        outline-width: calc(2.5px / var(--zoom, 0.5));
        outline-offset: calc(1px / var(--zoom, 0.5));
      }
      .low-zoom .card.selected {
        box-shadow: 0 0 0 calc(2px / var(--zoom, 0.5)) var(--vscode-focusBorder);
      }
      .low-zoom .card.needs-you.selected {
        box-shadow:
          0 0 0 calc(3px / var(--zoom, 0.5)) color-mix(in srgb, var(--accent) 24%, transparent),
          0 0 0 calc(5px / var(--zoom, 0.5)) var(--vscode-focusBorder);
      }
      .low-zoom .card .card-title {
        flex: 1;
        min-width: 0;
      }
      .main-split {
        display: flex;
        flex: 1;
        position: relative;
        overflow: hidden;
      }
      .canvas-area {
        flex: 1;
        position: relative;
        overflow: hidden;
        cursor: grab;
      }
      .canvas-area.panning {
        cursor: grabbing;
      }
      .header-pinned-strip {
        position: absolute;
        top: 0;
        left: 0;
        right: 0;
        height: 28px;
        overflow: hidden;
        pointer-events: none;
        z-index: 5;
      }
      .header-transformed-track {
        position: absolute;
        top: 0;
        left: 0;
        height: 100%;
        transform-origin: 0 0;
      }
      .column-header {
        position: absolute;
        top: 6px;
        font-size: 0.85em;
        font-weight: 600;
        text-transform: uppercase;
        letter-spacing: 0.05em;
        color: var(--escurel-muted);
        white-space: nowrap;
        pointer-events: none;
      }
      .transformed-viewport {
        position: absolute;
        top: 0;
        left: 0;
        transform-origin: 0 0;
      }
      .wires-layer {
        position: absolute;
        top: 0;
        left: 0;
        pointer-events: none;
        overflow: visible;
      }
      .wire {
        fill: none;
        /* A line that carries meaning (what led to what) needs 3:1 against the canvas (WCAG 1.4.11). A
           40% tint of the foreground reached only about 2.3:1 on a white canvas, and a theme that sets
           contrastBorder to a pale rule (the calm one did) made the connectors vanish. 70% reads at
           3:1 or better on the light, dark and calm canvases; high contrast keeps its own border. */
        stroke: var(
          --vscode-contrastBorder,
          color-mix(in srgb, var(--vscode-foreground) 70%, var(--vscode-editor-background))
        );
        stroke-width: 1.5px;
      }
      .wire-head {
        fill: var(
          --vscode-contrastBorder,
          color-mix(in srgb, var(--vscode-foreground) 70%, var(--vscode-editor-background))
        );
      }
      .wire-head.emphasised {
        fill: var(--vscode-focusBorder);
      }
      .wire.solid {
        stroke-dasharray: none;
      }
      .wire.promoted {
        stroke-dasharray: 6 3;
      }
      .wire.sent {
        stroke-dasharray: 2 3;
      }
      .wire.emphasised {
        stroke: var(--vscode-focusBorder);
        stroke-width: 3px;
      }
      .card {
        position: absolute;
        box-sizing: border-box;
        background: var(--vscode-editorWidget-background, var(--vscode-editor-background));
        /* The theme's widget border was one or two levels off the background in light and dark, so
           a card lost its edge. A tint of the foreground keeps it visible; high contrast keeps its own. */
        border: 1px solid
          var(
            --vscode-contrastBorder,
            color-mix(in srgb, var(--vscode-foreground) 32%, transparent)
          );
        border-radius: 4px;
        padding: 6px 10px;
        overflow: hidden;
        display: flex;
        flex-direction: column;
        justify-content: space-between;
        cursor: pointer;
        outline: none;
      }
      .card:hover {
        border-color: var(--vscode-focusBorder);
      }
      .card.selected {
        border-color: var(--vscode-focusBorder);
        box-shadow: 0 0 0 1px var(--vscode-focusBorder);
      }
      .card:focus-visible {
        outline: 2px solid var(--vscode-focusBorder);
        outline-offset: 1px;
      }
      .card-header {
        display: flex;
        align-items: center;
        gap: 6px;
        min-width: 0;
      }
      .type-icon {
        display: inline-flex;
        flex-shrink: 0;
        color: var(--accent, var(--escurel-muted));
      }
      .type-qualifier {
        min-width: 0;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
        font-weight: 600;
        color: var(--vscode-foreground);
      }
      .low-zoom .card .type-qualifier {
        display: none;
      }
      .type-label {
        font-size: 0.8em;
        font-weight: 600;
        text-transform: uppercase;
        letter-spacing: 0.06em;
        color: var(--accent, var(--escurel-muted));
      }
      .type-line {
        display: flex;
        gap: 6px;
        align-items: baseline;
        min-width: 0;
      }
      .type-line .card-subtitle {
        flex: 1;
        min-width: 0;
      }
      /* Each type has its own accent colour, drawn as a bar on the card's left edge. The icon and
         the type word say the same thing, so colour is never the only cue. */
      .type-event {
        --accent: var(--escurel-event);
      }
      .type-cascade {
        --accent: var(--vscode-charts-yellow, var(--escurel-event));
      }
      .type-run {
        --accent: var(--escurel-run);
      }
      .type-changeset {
        --accent: var(--escurel-skill);
      }
      .type-page {
        --accent: var(--escurel-instance);
      }
      .card {
        border-left: 4px solid var(--accent, var(--escurel-border));
      }
      .card.compact {
        padding: 4px 10px;
        justify-content: center;
        gap: 3px;
        background: transparent;
      }
      .card.compact .card-title {
        font-weight: 500;
      }
      .compact-line {
        display: flex;
        align-items: center;
        gap: 6px;
        min-width: 0;
      }
      /* Work that waits on a person: a strong accent in the warning colour, a halo (static, no
         animation) and a badge. The badge and the reason are words, so it is not colour alone. */
      .card.needs-you {
        --accent: var(--vscode-editorWarning-foreground, var(--escurel-event));
        border: 2px solid var(--accent);
        border-left-width: 6px;
        background: color-mix(
          in srgb,
          var(--accent) 8%,
          var(--vscode-editorWidget-background, var(--vscode-editor-background))
        );
        box-shadow:
          0 0 0 3px color-mix(in srgb, var(--accent) 24%, transparent),
          0 2px 8px var(--vscode-widget-shadow, transparent);
      }
      .card.needs-you.selected {
        /* Selection is a ring BEYOND the halo: the warning border and halo stay. */
        border-color: var(--accent);
        box-shadow:
          0 0 0 3px color-mix(in srgb, var(--accent) 24%, transparent),
          0 0 0 5px var(--vscode-focusBorder);
      }
      .needs-row {
        display: flex;
        align-items: center;
        gap: 8px;
        min-width: 0;
      }
      .needs-badge {
        display: inline-flex;
        align-items: center;
        gap: 4px;
        flex-shrink: 0;
        padding: 1px 8px 1px 6px;
        border-radius: 10px;
        border: 1px solid var(--accent);
        background: color-mix(in srgb, var(--accent) 30%, transparent);
        color: var(--vscode-foreground);
        font-size: 0.85em;
        font-weight: 700;
      }
      .needs-reason {
        font-size: 0.85em;
        color: var(--vscode-foreground);
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }
      .changeset-author {
        font-size: 0.85em;
        color: var(--escurel-muted);
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
      }
      .draft-list {
        display: flex;
        flex-direction: column;
        gap: 2px;
        margin: 2px 0;
      }
      .draft-entry {
        all: unset;
        box-sizing: border-box;
        display: block;
        height: 20px;
        line-height: 20px;
        padding: 0 4px;
        font-size: 0.85em;
        color: var(--vscode-textLink-foreground);
        cursor: pointer;
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
      }
      .draft-entry:hover {
        text-decoration: underline;
      }
      .draft-entry:focus-visible {
        outline: 1px solid var(--vscode-focusBorder);
      }
      .draft-more {
        all: unset;
        box-sizing: border-box;
        display: block;
        height: 20px;
        line-height: 20px;
        padding: 0 4px;
        font-size: 0.85em;
        color: var(--vscode-textLink-foreground);
        cursor: pointer;
      }
      .draft-more:hover {
        text-decoration: underline;
      }
      .draft-more:focus-visible {
        outline: 1px solid var(--vscode-focusBorder);
      }
      .review-btn {
        background: var(--vscode-button-secondaryBackground);
        color: var(--vscode-button-secondaryForeground, var(--vscode-foreground));
        border: 1px solid var(--vscode-button-border, var(--escurel-border));
        font-size: 0.85em;
        padding: 1px 6px;
        border-radius: 2px;
      }
      .gate-actions button[aria-disabled='true'] {
        opacity: 0.55;
        cursor: not-allowed;
      }
      .gate-reason {
        flex-basis: 100%;
        font-size: 0.85em;
        color: var(--escurel-muted);
      }
      .gate-actions {
        flex-wrap: wrap;
      }
      .lane-divider {
        position: absolute;
        left: 0;
        height: 0;
        border-top: 1px dashed
          var(
            --vscode-contrastBorder,
            color-mix(in srgb, var(--vscode-foreground) 40%, var(--vscode-editor-background))
          );
        pointer-events: none;
      }
      .lane-caption {
        position: absolute;
        font-size: 0.85em;
        color: var(--escurel-muted);
        white-space: nowrap;
        pointer-events: none;
      }
      .card-title {
        font-weight: 600;
        font-size: 0.9em;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
        flex: 1;
      }
      .card-subtitle {
        font-size: 0.85em;
        color: var(--escurel-muted);
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }
      .collapse-toggle {
        font-size: 0.85em;
        padding: 0 4px;
        line-height: 1.2;
        border: 1px solid var(--escurel-border);
        border-radius: 2px;
        color: var(--escurel-muted);
        background: transparent;
      }
      .collapse-toggle:hover {
        color: var(--vscode-foreground);
        border-color: var(--vscode-focusBorder);
      }
      .meta-line:first-child {
        color: var(--vscode-foreground);
      }
      .meta-lines {
        display: flex;
        flex-direction: column;
        gap: 2px;
        margin: 2px 0;
      }
      .meta-line {
        /* 11px at the editor's 13px: the cards were unreadable at 9.75px in dim grey. */
        font-size: 0.85em;
        color: var(--escurel-muted);
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }
      .card-footer {
        display: flex;
        align-items: center;
        gap: 6px;
        flex-wrap: wrap;
        margin-top: 2px;
      }
      .gate-actions {
        display: inline-flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
      }
      .gate-actions button {
        min-height: 24px;
        box-sizing: border-box;
        cursor: pointer;
      }
      .promote-btn {
        /* charts.green is a LIGHT green in dark and high-contrast themes; white on it was 1.8:1. */
        background: color-mix(in srgb, var(--escurel-run) 55%, black);
        color: var(--vscode-button-foreground);
        border: 1px solid transparent;
        font-size: 0.85em;
        padding: 3px 10px;
        border-radius: 2px;
      }
      .approve-btn {
        background: var(--vscode-button-background);
        color: var(--vscode-button-foreground);
        border: 1px solid var(--vscode-button-border, transparent);
        font-size: 0.85em;
        padding: 3px 10px;
        border-radius: 2px;
      }
      .retry-btn {
        background: var(--vscode-button-secondaryBackground);
        color: var(--vscode-button-secondaryForeground);
        border: 1px solid var(--vscode-button-border, var(--vscode-contrastBorder, transparent));
        font-size: 0.85em;
        padding: 3px 10px;
        border-radius: 2px;
      }
      .discard-btn {
        /* Quiet on purpose: available, never competing with Promote. No fill, no border (the
           wording and the red text are the cue), underlined on hover and focus. */
        background: transparent;
        color: var(--vscode-errorForeground);
        border: 1px solid transparent;
        font-size: 0.85em;
        padding: 3px 8px;
        border-radius: 2px;
      }
      .discard-btn:hover,
      .discard-btn:focus-visible {
        text-decoration: underline;
      }
      .status-message {
        display: flex;
        flex-direction: column;
        align-items: center;
        justify-content: center;
        gap: 12px;
        padding: 48px 16px;
        color: var(--escurel-muted);
        font-size: 1.1em;
      }
      .status-message.error {
        color: var(--vscode-errorForeground);
      }
      .reconnect {
        background: var(--vscode-button-background);
        color: var(--vscode-button-foreground);
        border: 1px solid transparent;
        padding: 4px 12px;
      }
      .reconnect:hover {
        background: var(--vscode-button-hoverBackground);
      }
    `]}willUpdate(e){if(e.has("view")&&this.view?.rootEventId!==this.lastRootEventId&&(this.lastRootEventId=this.view?.rootEventId,this.firstViewApplied=!1),this.selectedNodeId&&(e.has("view")||e.has("layout"))&&!this.view?.nodes.some(t=>t.id===this.selectedNodeId)&&(this.selectedNodeId=""),e.has("focus")||e.has("layout")){let t=this.layout?.nodes.filter(s=>!s.hidden)??[];t.some(s=>s.id===this.focusedNodeId)||(this.focusedNodeId=this.focus?.first&&t.some(s=>s.id===this.focus?.first)?this.focus.first:t[0]?.id??"")}}updated(){let e=this.shadowRoot?.querySelector(".canvas-area")??void 0;if(this.observeArea(e),this.firstViewApplied||!this.layout||!this.view||!e||!e.clientWidth)return;this.firstViewApplied=!0;let t=Ns(this.layout,Os(this.view,this.layout),{width:e.clientWidth,height:e.clientHeight});queueMicrotask(()=>{this.viewport=t})}observeArea(e){if(e===this.observedArea||(this.resizeObserver?.disconnect(),this.observedArea=e,!e))return;let t=()=>{let n=this.observedArea;n&&(n.clientWidth!==this.areaSize.width||n.clientHeight!==this.areaSize.height)&&(this.areaSize={width:n.clientWidth,height:n.clientHeight})};queueMicrotask(t),typeof ResizeObserver<"u"&&(this.resizeObserver=new ResizeObserver(t),this.resizeObserver.observe(e))}disconnectedCallback(){this.resizeObserver?.disconnect(),this.resizeObserver=void 0,this.observedArea=void 0,super.disconnectedCallback()}selectNode(e){this.selectedNodeId=e,this.focusedNodeId=e,this.panToFocusedNode()}focusNode(e){this.focusedNodeId=e,this.panToFocusedNode(),this.updateComplete.then(()=>{this.shadowRoot?.querySelector(`.card[data-node-id="${e}"]`)?.focus()})}panToFocusedNode(){let e=this.layout?.nodes.find(n=>n.id===this.focusedNodeId),t=this.shadowRoot?.querySelector(".canvas-area");if(e&&t){let n={width:t.clientWidth||800,height:t.clientHeight||600};this.viewport=As(this.viewport,e,n,20)}}renderChip(e){let t=At(e.text),n=t.icon==="check"?Be():t.icon==="cross"?Bt():t.icon==="sync"?et():t.icon==="clock"?zt():c;return o`<span class="chip ${e.tone} state-${Bs(e.text)}" title=${e.text}
      >${n}${t.text}</span
    >`}fit(){if(!this.layout)return;let e=this.shadowRoot?.querySelector(".canvas-area"),t={width:e?.clientWidth||800,height:e?.clientHeight||600},n=Ps(this.layout.bounds,t,20,1);this.viewport={...n,y:Math.min(n.y,Ql)}}zoomBy(e){let t=this.shadowRoot?.querySelector(".canvas-area"),n={x:(t?.clientWidth||800)/2,y:(t?.clientHeight||600)/2};this.viewport=ai(this.viewport,n,this.viewport.zoom*e)}send(e){this.dispatchEvent(new CustomEvent("escurel-message",{detail:e,bubbles:!0,composed:!0}))}handlePointerDown(e){let t=e.target;t.closest(".card")||t.closest(".toolbar")||t.closest("button")||(this.isPanning=!0,this.panStart={x:e.clientX,y:e.clientY},this.viewportStart={x:this.viewport.x,y:this.viewport.y},e.currentTarget.setPointerCapture(e.pointerId))}handlePointerMove(e){if(!this.isPanning)return;let t=e.clientX-this.panStart.x,n=e.clientY-this.panStart.y;this.viewport={...this.viewport,x:this.viewportStart.x+t,y:this.viewportStart.y+n}}handlePointerUp(e){if(this.isPanning){this.isPanning=!1;try{e.currentTarget.releasePointerCapture(e.pointerId)}catch{}}}handleWheel(e){e.preventDefault();let t=e.currentTarget.getBoundingClientRect(),n={x:e.clientX-t.left,y:e.clientY-t.top},s=e.deltaY<0?1.1:.9;this.viewport=ai(this.viewport,n,this.viewport.zoom*s)}handleCardKeydown(e,t){if(e.target===e.currentTarget)switch(e.key){case"ArrowRight":{let n=this.focus?.steps[t]?.next;n&&(e.preventDefault(),this.focusNode(n));break}case"ArrowLeft":{let n=this.focus?.steps[t]?.back;n&&(e.preventDefault(),this.focusNode(n));break}case"ArrowUp":{let n=this.focus?.steps[t]?.up;n&&(e.preventDefault(),this.focusNode(n));break}case"ArrowDown":{let n=this.focus?.steps[t]?.down;n&&(e.preventDefault(),this.focusNode(n));break}case"Enter":{e.preventDefault(),this.send({type:"open-node",nodeId:t});break}case" ":{e.preventDefault(),this.selectNode(t),this.send({type:"select-node",nodeId:t});break}case"Escape":{e.preventDefault(),this.shadowRoot?.querySelector(".toolbar button")?.focus();break}case"+":case"=":{e.preventDefault(),this.zoomBy(1.25);break}case"-":case"_":{e.preventDefault(),this.zoomBy(.8);break}case"0":{e.preventDefault(),this.fit();break}}}treeLevel(e){let t=new Map(this.view?.nodes.map(a=>[a.id,a.parent])),n=1,s=new Set;for(let a=t.get(e);a&&!s.has(a);a=t.get(a))s.add(a),n+=1;return n}renderChangesetDetails(e){let t=e.changeset;if(!t||e.emphasis!=="needs-you")return c;let n=lr(t.at,this.clock()),s=[t.author,n].filter(Boolean).join(" \xB7 "),a=t.drafts.slice(0,4),l=t.drafts.length-a.length;return o`
      ${s?o`<div class="changeset-author" title="${t.at??""}">${s}</div>`:c}
      <div class="draft-list">
        ${a.map(d=>o`<button
              class="draft-entry"
              title="Open ${d.title}"
              @click=${p=>{p.stopPropagation(),this.send({type:"open-node",nodeId:d.id})}}
            >
              ${d.title}
            </button>`)}
        ${l>0?o`<button
                class="draft-more"
                title="Open the whole changeset"
                @click=${d=>{d.stopPropagation(),this.send({type:"open-node",nodeId:e.id})}}
              >
                +${l} more
              </button>`:c}
      </div>
    `}renderScrollbars(){if(!this.layout)return c;let e=Vs(this.viewport,this.layout.bounds,this.areaSize),t=(s,a)=>{let l=s==="h"?{left:`${a.pos*100}%`,width:`${a.size*100}%`}:{top:`${a.pos*100}%`,height:`${a.size*100}%`};return o`<div
        class="scroll-track ${s}"
        aria-hidden="true"
        @pointerdown=${d=>d.stopPropagation()}
      >
        <div
          class="scroll-thumb ${s}"
          ${Re(l)}
          @pointerdown=${d=>this.startThumbDrag(d,s)}
          @pointermove=${d=>this.moveThumbDrag(d)}
          @pointerup=${()=>this.thumbDrag=void 0}
          @pointercancel=${()=>this.thumbDrag=void 0}
        ></div>
      </div>`},n=Hs(this.layout,this.viewport,this.areaSize.width);return o`${e.h?t("h",e.h):c}${e.v?t("v",e.v):c}${n>0?o`<div class="edge-fade" aria-hidden="true"></div>
            <button
              class="edge-more"
              title="Show the rest of the thread"
              @pointerdown=${s=>s.stopPropagation()}
              @click=${()=>this.panRight()}
            >
              ${n} more ${n===1?"stage":"stages"} →
            </button>`:c}`}panRight(){if(!this.layout)return;let e=this.areaSize.width||800,t=e-this.layout.bounds.width*this.viewport.zoom;this.viewport={...this.viewport,x:Math.max(t,this.viewport.x-Math.round(e*.8))}}startThumbDrag(e,t){e.stopPropagation(),this.thumbDrag={axis:t,start:t==="h"?e.clientX:e.clientY,origin:t==="h"?this.viewport.x:this.viewport.y},e.currentTarget.setPointerCapture(e.pointerId)}moveThumbDrag(e){let t=this.thumbDrag;if(!t||!this.layout)return;let n=t.axis==="h"?this.areaSize.width:this.areaSize.height,s=(t.axis==="h"?this.layout.bounds.width:this.layout.bounds.height)*this.viewport.zoom;if(n<=0)return;let a=((t.axis==="h"?e.clientX:e.clientY)-t.start)*(s/n),l=Math.min(0,n-s),d=Math.max(l,Math.min(0,t.origin-a));this.viewport=t.axis==="h"?{...this.viewport,x:d}:{...this.viewport,y:d}}renderCard(e,t,n){let s=e.id===this.focusedNodeId,a=e.id===this.selectedNodeId,l=Ds(e,this.view?.rootEventId??""),d=e.emphasis==="compact",p=e.needsYou,h=[`${l.label}: ${e.title}${l.qualifier?` (${l.qualifier})`:""}`,e.subtitle,e.state,p?`needs you: ${p.text}`:void 0].filter(Boolean).join(", "),u=d||n?[`${l.label}: ${e.title}${l.qualifier?` (${l.qualifier})`:""}`,e.subtitle,e.state,p?.text,...e.meta].filter(Boolean).join(`
`):c,f=e.subtitle&&e.subtitle!==l.label?e.subtitle:void 0,m=e.children.some(x=>this.layout?.nodes.find(y=>y.id===x)?.hidden===!0);return o`
      <div
        class="card type-${l.type} ${d?"compact":""} ${p?"needs-you":""} ${a?"selected":""}"
        data-node-id="${e.id}"
        role="treeitem"
        aria-level="${this.treeLevel(e.id)}"
        aria-selected="${a?"true":"false"}"
        aria-label="${h}"
        title=${u}
        aria-expanded="${e.collapsible?m?"false":"true":c}"
        tabindex="${s?"0":"-1"}"
        ${Re({left:`${t.x}px`,top:`${t.y}px`,width:`${t.width}px`,height:`${t.height}px`})}
        @click=${()=>{this.selectNode(e.id),this.send({type:"select-node",nodeId:e.id})}}
        @dblclick=${()=>this.send({type:"open-node",nodeId:e.id})}
        @pointerenter=${()=>this.hoveredNodeId=e.id}
        @pointerleave=${()=>{this.hoveredNodeId===e.id&&(this.hoveredNodeId="")}}
        @keydown=${x=>this.handleCardKeydown(x,e.id)}
      >
        <div class="card-header">
          <span class="type-icon">${Es(l.type)}</span>
          <span class="card-title" title="${e.title}">${e.title}</span>
          ${e.collapsible?o`<button
                  class="collapse-toggle"
                  aria-label="Toggle collapse ${e.title}"
                  @click=${x=>{x.stopPropagation(),this.send({type:"toggle-collapse",nodeId:e.id})}}
                >
                  ${m?"\u25B6":"\u25BC"}
                </button>`:c}
        </div>
        ${d?o`<div class="compact-line">
                <span class="type-label">${l.label}</span>
                ${l.qualifier?o`<span class="type-qualifier" title=${l.qualifier}
                        >${l.qualifier}</span
                      >`:c}
                ${e.chips.map(x=>this.renderChip(x))}
              </div>`:o`<div class="type-line">
                  <span class="type-label">${l.label}</span>
                  ${l.qualifier?o`<span class="type-qualifier" title=${l.qualifier}
                          >${l.qualifier}</span
                        >`:c}
                  ${f?o`<span class="card-subtitle" title="${f}">${f}</span>`:c}
                </div>
                ${p?o`<div class="needs-row">
                        <span class="needs-badge"
                          >${Cs()}<span class="needs-text">Needs you</span></span
                        >
                        <span class="needs-reason" title="${p.text}">${p.text}</span>
                      </div>`:c}
                ${this.renderChangesetDetails(e)}
                ${e.meta.length&&!e.changeset?.drafts.length?o`<div class="meta-lines">
                        ${e.meta.slice(0,4).map(x=>o`<div class="meta-line">${x}</div>`)}
                      </div>`:c}`}
        ${d?c:o`<div class="card-footer">
                ${e.chips.map(x=>this.renderChip(x))}
                ${p?.reason==="approve-plan"?o`<div class="gate-actions">
                        <button
                          class="approve-btn"
                          @click=${x=>{x.stopPropagation(),this.send({type:"run-control",action:"approve",runId:e.id})}}
                        >
                          Approve plan
                        </button>
                      </div>`:p?.reason==="failed"?o`<div class="gate-actions">
                          <button
                            class="retry-btn"
                            @click=${x=>{x.stopPropagation(),this.send({type:"run-control",action:"retry",runId:e.id})}}
                          >
                            Retry
                          </button>
                        </div>`:c}
                ${e.gate?o`<div class="gate-actions">
                        <button
                          class="promote-btn"
                          aria-disabled=${e.gate.disabledReason?"true":c}
                          @click=${x=>{x.stopPropagation(),!e.gate?.disabledReason&&this.send({type:"promote",changesetId:e.gate?.changesetId,draftId:e.gate?.draftId})}}
                        >
                          ${e.kind==="changeset"?`Promote all ${e.gate.drafts}`:"Promote"}
                        </button>
                        <button
                          class="discard-btn"
                          aria-disabled=${e.gate.disabledReason?"true":c}
                          @click=${x=>{x.stopPropagation(),!e.gate?.disabledReason&&this.send({type:"discard",changesetId:e.gate?.changesetId,draftId:e.gate?.draftId})}}
                        >
                          Discard
                        </button>
                        ${e.kind==="changeset"?o`<button
                                class="review-btn"
                                @click=${x=>{x.stopPropagation(),this.send({type:"open-node",nodeId:e.id})}}
                              >
                                Review changes
                              </button>`:c}
                        ${e.gate.disabledReason?o`<span class="gate-reason">${e.gate.disabledReason}</span>`:c}
                      </div>`:c}
              </div>`}
      </div>
    `}render(){if(this.error)return o`
        <div class="status-message error" role="alert">
          <span>${this.error.message}</span>
          ${this.error.canReconnect?o`<button class="reconnect" @click=${()=>this.send({type:"refresh"})}>
                  Reconnect
                </button>`:o`<span class="muted">Close this panel and open the thread again.</span>`}
        </div>
      `;if(!this.view||!this.layout||!this.focus)return o`<div class="status-message" role="status">Loading thread…</div>`;if(this.view.nodes.length===0)return o`<div class="status-message empty" role="status">No events in this thread.</div>`;let e=zs(this.viewport.zoom),t=new Map(this.view.nodes.map(s=>[s.id,s])),n=this.layout.nodes.filter(s=>!s.hidden);return o`
      <div class="toolbar" role="group" aria-label="Thread canvas controls">
        <button aria-label="Zoom out" @click=${()=>this.zoomBy(.8)}>−</button>
        <span class="zoom-level" aria-live="polite">${Math.round(this.viewport.zoom*100)}%</span>
        ${e?o`<span class="zoom-hint" title="Zoomed out: cards show icon, type, title and state, without their details. Zoom in to 85% for the details.">overview</span>`:c}
        <button aria-label="Zoom in" @click=${()=>this.zoomBy(1.25)}>+</button>
        <button aria-label="Fit graph to view" data-action="fit" @click=${()=>this.fit()}>
          Fit
        </button>
        <button
          aria-label="Expand all"
          data-action="expand-all"
          @click=${()=>this.send({type:"expand-all"})}
        >
          Expand all
        </button>
      </div>

      <div class="main-split">
        <div
          class="canvas-area ${this.isPanning?"panning":""} ${e?"low-zoom":""}"
          ${Re({"--zoom":String(this.viewport.zoom)})}
          role="tree"
          aria-label="Thread execution tree"
          @pointerdown=${this.handlePointerDown}
          @pointermove=${this.handlePointerMove}
          @pointerup=${this.handlePointerUp}
          @pointercancel=${this.handlePointerUp}
          @wheel=${this.handleWheel}
        >
          <div class="header-pinned-strip">
            <div
              class="header-transformed-track"
              ${Re({transform:`translateX(${this.viewport.x}px)`})}
            >
              ${this.layout.columnHeaders.map(s=>o`<div
                    class="column-header"
                    role="heading"
                    aria-level="2"
                    aria-label=${s.label}
                    ${Re({left:`${s.x*this.viewport.zoom}px`})}
                  >
                    ${e?s.label.split("\xB7")[0].trim():s.label}
                  </div>`)}
            </div>
          </div>

          <div
            class="transformed-viewport"
            ${Re({transform:`translate(${this.viewport.x}px, ${this.viewport.y}px) scale(${this.viewport.zoom})`})}
          >
            <svg
              class="wires-layer"
              width="${this.layout.bounds.width}"
              height="${this.layout.bounds.height}"
            >
              <defs>
                <!-- The arrowhead at the end of a connector: what the line leads to. -->
                <marker
                  id="wire-head"
                  viewBox="0 0 10 10"
                  refX="9"
                  refY="5"
                  markerWidth="6"
                  markerHeight="6"
                  orient="auto"
                >
                  <path class="wire-head" d="M0 1 L10 5 L0 9 z" />
                </marker>
                <marker
                  id="wire-head-emphasised"
                  viewBox="0 0 10 10"
                  refX="9"
                  refY="5"
                  markerWidth="5"
                  markerHeight="5"
                  orient="auto"
                >
                  <path class="wire-head emphasised" d="M0 1 L10 5 L0 9 z" />
                </marker>
              </defs>
              ${this.layout.wires.map(s=>{let a=s.from===this.selectedNodeId||s.to===this.selectedNodeId||s.from===this.hoveredNodeId||s.to===this.hoveredNodeId;return we`<path
                  d="${s.path}"
                  class="wire ${s.style} ${a?"emphasised":""}"
                  marker-end="url(#${a?"wire-head-emphasised":"wire-head"})"
                />`})}
            </svg>

            ${this.layout.lanes.filter(s=>s.index>0).map(s=>o`
                  <div
                    class="lane-divider"
                    aria-hidden="true"
                    ${Re({top:`${s.y-6}px`,width:`${this.layout.bounds.width}px`})}
                  ></div>
                  <div
                    class="lane-caption"
                    aria-hidden="true"
                    ${Re({top:`${s.y-24}px`,left:`${32}px`})}
                  >
                    follow-up${s.title?o` · ${s.title}`:c}
                  </div>
                `)}
            ${n.map(s=>{let a=t.get(s.id);return a?this.renderCard(a,s,e):c})}
          </div>
          ${this.renderScrollbars()}
        </div>
      </div>
    `}};g([w({attribute:!1})],ve.prototype,"view",2),g([w({attribute:!1})],ve.prototype,"layout",2),g([w({attribute:!1})],ve.prototype,"focus",2),g([w({attribute:!1})],ve.prototype,"error",2),g([w({attribute:!1})],ve.prototype,"clock",2),g([v()],ve.prototype,"focusedNodeId",2),g([v()],ve.prototype,"selectedNodeId",2),g([v()],ve.prototype,"hoveredNodeId",2),g([v()],ve.prototype,"viewport",2),g([v()],ve.prototype,"isPanning",2),g([v()],ve.prototype,"areaSize",2);customElements.get("escurel-thread-canvas")||customElements.define("escurel-thread-canvas",ve);var ci=class extends L{constructor(){super(...arguments);this.onWikilink=e=>{e.stopPropagation(),this.emit({type:"open-wikilink",wikilink:e.detail})}}static{this.properties={state:{attribute:!1}}}static{this.styles=[N,ce,B`
      :host {
        display: flex;
        flex-direction: column;
        height: 100vh;
        box-sizing: border-box;
        background: var(--vscode-sideBar-background, var(--vscode-editor-background));
      }
      header {
        display: flex;
        gap: 6px;
        align-items: center;
        padding: 6px 8px;
        border-bottom: 1px solid var(--escurel-border);
      }
      header .title {
        flex: 1;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
        font-weight: 600;
      }
      details.recent {
        padding: 2px 8px 6px;
        border-bottom: 1px solid var(--escurel-border);
      }
      details.recent ul {
        list-style: none;
        margin: 4px 0 0;
        padding: 0;
        max-height: 30vh;
        overflow: auto;
      }
      details.recent button {
        width: 100%;
        text-align: left;
        border-color: transparent;
      }
      .log {
        flex: 1;
        overflow: auto;
        padding: 8px;
        display: flex;
        flex-direction: column;
        gap: 10px;
      }
      .msg .who {
        font-size: 0.9em;
        color: var(--escurel-muted);
        margin-bottom: 2px;
      }
      .msg.user .text {
        white-space: pre-wrap;
        padding: 4px 8px;
        border-left: 2px solid var(--escurel-instance);
      }
      .msg.assistant .text {
        padding: 0 8px;
        border-left: 2px solid var(--escurel-run);
      }
      .msg.assistant.failed .text,
      .msg.assistant.cancelled .text {
        border-left-color: var(--escurel-run-failed);
      }
      .state-word {
        font-weight: 600;
      }
      .pending,
      .notice,
      .empty {
        color: var(--escurel-muted);
        font-style: italic;
      }
      .row-actions {
        margin-top: 4px;
      }
      .row-actions button {
        color: var(--vscode-textLink-foreground);
        border-color: transparent;
        padding: 0 4px;
      }
      .focus {
        display: flex;
        flex-wrap: wrap;
        gap: 4px;
        padding: 6px 8px 0;
        border-top: 1px solid var(--escurel-border);
      }
      .focus .chip {
        display: inline-flex;
        align-items: center;
        gap: 2px;
        padding: 0 0 0 6px;
        border: 1px solid var(--escurel-instance);
        border-radius: 10px;
        font-size: 0.9em;
      }
      .focus .chip button {
        border-color: transparent;
        padding: 0 6px;
      }
      form {
        display: flex;
        gap: 6px;
        padding: 6px 8px 8px;
        border-top: 1px solid var(--escurel-border);
      }
      textarea {
        flex: 1;
        resize: vertical;
        min-height: 2.6em;
        font: inherit;
        color: var(--vscode-input-foreground);
        background: var(--vscode-input-background);
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        padding: 4px;
      }
      textarea:focus-visible {
        outline: 1px solid var(--vscode-focusBorder);
      }
      .send {
        align-self: flex-end;
        color: var(--vscode-button-foreground);
        background: var(--vscode-button-background);
      }
      .status {
        padding: 12px 8px;
        color: var(--escurel-muted);
      }
    `]}emit(e){this.dispatchEvent(new CustomEvent("escurel-message",{detail:e,bubbles:!0,composed:!0}))}connectedCallback(){super.connectedCallback(),this.addEventListener("escurel-wikilink",this.onWikilink)}disconnectedCallback(){this.removeEventListener("escurel-wikilink",this.onWikilink),super.disconnectedCallback()}send(e){let t=e.querySelector("textarea"),n=t.value.trim();!n||!this.state?.canSend||(this.emit({type:"send",text:n}),t.value="")}onKeydown(e){e.key!=="Enter"||e.shiftKey||e.isComposing||(e.preventDefault(),this.send(e.currentTarget.form))}row(e){switch(e.kind){case"user":return o`<div class="msg user" role="article" aria-label="Your question">
          <div class="who">You</div>
          <div class="text">${e.text}</div>
        </div>`;case"assistant":{let t=e.status==="failed"?"Failed":e.status==="cancelled"?"Stopped":"";return o`<div
          class="msg assistant ${e.status}"
          role="article"
          aria-label=${t?`Answer (${t.toLowerCase()})`:"Answer"}
        >
          <div class="who">
            Escurel${t?o` · <span class="state-word">${t}</span>`:c}
          </div>
          <div class="text md">${ee(e.text)}</div>
          ${e.runId||e.drafts.length?this.rowActions(e):c}
        </div>`}case"pending":return o`<div class="pending" role="status" aria-busy="true">${e.text}</div>`;case"notice":return o`<div class="notice" role="status">${e.text}</div>`}}rowActions(e){return o`<div class="row-actions">
      ${e.drafts.map((t,n)=>o`<button
            type="button"
            class="review"
            title="Open the proposed change to approve or discard it"
            @click=${()=>this.emit({type:"review-draft",key:e.key,index:n})}
          >
            Review change ${n+1}
          </button>`)}
      ${e.runId?o`<button
              type="button"
              class="show-run"
              @click=${()=>this.emit({type:"show-run",key:e.key})}
            >
              Show how I got this
            </button>`:c}
    </div>`}render(){let e=this.state;return e?e.status!=="ready"?o`<div class="status" role="status">${e.message??""}</div>`:o`
      <header>
        <span class="title">${e.current?.title??"New chat"}</span>
        <button type="button" class="new" @click=${()=>this.emit({type:"new-chat"})}>
          New chat
        </button>
      </header>
      ${e.recent.length?o`<details class="recent">
              <summary>Recent</summary>
              <ul>
                ${e.recent.map(t=>o`<li>
                      <button
                        type="button"
                        aria-current=${e.current?.key===t.key?"true":"false"}
                        @click=${()=>this.emit({type:"open-conversation",key:t.key})}
                      >
                        ${t.title}
                      </button>
                    </li>`)}
              </ul>
            </details>`:c}
      <div class="log" role="log" aria-live="polite" aria-label="Conversation">
        ${e.rows.length?e.rows.map(t=>this.row(t)):o`<p class="empty">Ask a question about what this knowledge base knows.</p>`}
      </div>
      ${e.focus.length?o`<div class="focus" role="group" aria-label="Focus for the next question">
              ${e.focus.map(t=>o`<span class="chip"
                    >${t.title}
                    <button
                      type="button"
                      aria-label=${`Remove ${t.title} from the focus`}
                      @click=${()=>this.emit({type:"remove-focus",key:t.key})}
                    >
                      ×
                    </button></span
                  >`)}
            </div>`:c}
      <form
        @submit=${t=>{t.preventDefault(),this.send(t.currentTarget)}}
      >
        <textarea
          aria-label="Ask a question"
          placeholder="Ask a question"
          title="Enter sends, Shift+Enter starts a new line"
          @keydown=${t=>this.onKeydown(t)}
        ></textarea>
        <button type="submit" class="send" ?disabled=${!e.canSend}>Send</button>
      </form>
    `:o`<div class="status" role="status">Loading…</div>`}};customElements.define("escurel-chat",ci);var ui=50;function Yl(r){let i=/^---\r?\n([\s\S]*?)\r?\n---\r?\n?([\s\S]*)$/.exec(r);if(!i)return{entries:[],body:r};let e=i[1]??"",t=i[2]??"",n=[];for(let s of e.split(/\r?\n/)){let a=s.trim();if(!a||a.startsWith("#"))continue;let l=a.indexOf(":");l<=0||n.push({key:a.slice(0,l).trim(),value:a.slice(l+1).trim().replace(/^["']|["']$/g,"")})}return{entries:n,body:t}}function Xl(r){let i=new Set,e=[],t=n=>{for(let s of n)if(s.t==="wikilink")i.add(`[[${s.target}]]`);else if(s.t==="link"){let a=s.c.map(l=>"v"in l?l.v:"").join("");$i(a,s.href)&&e.push(`Link label "${a}" differs from destination host ${wi(s.href)}`)}else"c"in s&&Array.isArray(s.c)&&t(s.c)};for(let n of ki(r))if("c"in n&&Array.isArray(n.c))if(n.t==="quote")for(let s of n.c)"c"in s&&Array.isArray(s.c)&&t(s.c);else t(n.c);else if(n.t==="ul"||n.t==="ol")for(let s of n.items)t(s);else n.t==="table"&&(n.head.forEach(t),n.rows.forEach(s=>s.forEach(t)));return{wikilinks:[...i],linkWarnings:e}}function Jl(r){return Number.isFinite(r)?new Date(r).toISOString().replace(".000Z","Z"):"unknown"}function Zl(){let r=Date.now();return{since:new Date(r-30*864e5).toISOString(),until:new Date(r).toISOString()}}var j=class extends L{constructor(){super(...arguments);this.activeTab="markdown";this.markdownSource="";this.initialQueryRef="";this.loading=!1;this.resolvedLinks={};this.tools=[];this.toolProfile="all";this.agents=[];this.runtimes=[];this.credentials=[];this.endpoints=[];this.endpointProbes=[];this.bindingProbes=[];this.packs=[];this.queryRef="";this.queryParamsText="{}";this.probingEndpoints=!1;this.probingBindings=!1;this.runningQuery=!1;this.webhookConfigured=!1;this.webhookDeliveries=[];this.loadedTabs=new Set}static{this.styles=[N,ce,B`
      :host {
        display: flex;
        flex-direction: column;
        box-sizing: border-box;
        width: 100%;
        max-width: 100%;
        min-width: 0;
        height: 100%;
        min-height: 0;
        overflow: hidden;
        container-type: inline-size;
        background: var(--vscode-editor-background);
        color: var(--vscode-foreground);
        font-family: var(--vscode-font-family);
        font-size: var(--vscode-font-size);
      }

      *,
      *::before,
      *::after {
        box-sizing: border-box;
      }

      header.shell-header {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px 16px;
        width: 100%;
        min-width: 0;
        padding: 10px 16px;
        background: var(--vscode-sideBar-background);
        border-bottom: 1px solid var(--escurel-border);
        flex-shrink: 0;
      }

      .brand {
        display: flex;
        align-items: center;
        gap: 8px;
        min-width: 0;
        font-weight: 600;
      }

      .meta {
        display: flex;
        align-items: center;
        gap: 6px;
        min-width: 0;
        max-width: 100%;
        flex-shrink: 0;
        color: var(--escurel-muted);
        font-size: 0.9em;
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
      }

      .meta-subject {
        min-width: 0;
        overflow: hidden;
        text-overflow: ellipsis;
      }

      .meta-tenant {
        flex-shrink: 0;
      }

      nav.tabs {
        display: flex;
        flex-wrap: wrap;
        gap: 4px;
        width: 100%;
        min-width: 0;
        padding: 6px 16px;
        background: var(--vscode-sideBar-background);
        border-bottom: 1px solid var(--escurel-border);
        flex-shrink: 0;
      }

      button.tab {
        appearance: none;
        font: inherit;
        background: transparent;
        color: var(--vscode-foreground);
        border: 1px solid transparent;
        border-radius: 6px;
        padding: 5px 10px;
        cursor: pointer;
      }

      button.tab:hover {
        background: var(--vscode-list-hoverBackground);
      }

      button.tab[aria-selected='true'] {
        background: var(--vscode-editor-background);
        border-color: var(--vscode-focusBorder);
        color: var(--vscode-textLink-foreground);
        font-weight: 600;
      }

      button.action {
        font: inherit;
        background: var(--vscode-button-background);
        color: var(--vscode-button-foreground);
        border: 1px solid transparent;
        border-radius: 6px;
        padding: 5px 10px;
        cursor: pointer;
      }

      button.action:hover:not(:disabled) {
        background: var(--vscode-button-hoverBackground);
      }

      button.action.secondary {
        background: var(--vscode-button-secondaryBackground);
        color: var(--vscode-button-secondaryForeground);
        border-color: var(--escurel-border);
      }

      button.action.secondary:hover:not(:disabled) {
        background: var(--vscode-button-secondaryHoverBackground);
      }

      button:focus-visible,
      textarea:focus-visible,
      input:focus-visible {
        outline: 2px solid var(--vscode-focusBorder);
        outline-offset: 1px;
      }

      main.shell-body {
        flex: 1;
        width: 100%;
        min-width: 0;
        min-height: 0;
        overflow: auto;
        padding: 14px 16px;
      }

      .tool-profile-bar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px 12px;
        margin-bottom: 12px;
      }

      .segmented {
        display: inline-flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 2px;
        padding: 3px;
        border-radius: 8px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background);
      }

      button.seg-btn {
        appearance: none;
        font: inherit;
        font-size: 0.88em;
        font-weight: 500;
        line-height: 1.2;
        padding: 5px 11px;
        border-radius: 6px;
        border: 1px solid transparent;
        background: transparent;
        color: var(--escurel-muted);
        cursor: pointer;
        white-space: nowrap;
      }

      button.seg-btn:hover {
        color: var(--vscode-foreground);
        background: var(--vscode-list-hoverBackground);
      }

      button.seg-btn[aria-pressed='true'] {
        background: color-mix(in srgb, var(--vscode-charts-blue) 14%, var(--vscode-editor-background));
        border-color: color-mix(in srgb, var(--vscode-charts-blue) 40%, var(--escurel-border));
        color: var(--vscode-textLink-foreground);
        font-weight: 600;
      }

      .tool-profile-hint {
        color: var(--escurel-muted);
        font-size: 0.85em;
      }

      .grid-two {
        display: grid;
        grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
        gap: 14px;
      }

      @container (max-width: 860px) {
        .grid-two {
          grid-template-columns: minmax(0, 1fr);
        }
      }

      .card {
        background: var(--vscode-editorWidget-background);
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        padding: 12px;
        margin-bottom: 12px;
      }

      .card h2,
      .card h3 {
        margin: 0 0 8px;
        font-size: 1em;
        font-weight: 600;
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
      }

      .badge {
        display: inline-flex;
        align-items: center;
        gap: 4px;
        padding: 1px 6px;
        border-radius: 999px;
        font-size: 0.8em;
        background: var(--vscode-badge-background);
        color: var(--vscode-badge-foreground);
        border: 1px solid var(--escurel-border);
      }

      .badge.ok,
      .badge.warn,
      .badge.bad,
      .badge.accent,
      .badge.admin {
        background: color-mix(in srgb, currentColor 12%, transparent);
        border-color: color-mix(in srgb, currentColor 35%, transparent);
      }

      .badge.ok {
        color: var(--vscode-charts-green);
      }

      .badge.warn {
        color: var(--vscode-editorWarning-foreground);
      }

      .badge.bad {
        color: var(--vscode-errorForeground);
      }

      .badge.accent {
        color: var(--vscode-charts-blue);
      }

      .badge.admin {
        color: var(--vscode-charts-purple);
      }

      .badge-row {
        display: flex;
        flex-wrap: wrap;
        gap: 4px;
      }

      textarea.md-input,
      input.field,
      textarea.field {
        width: 100%;
        box-sizing: border-box;
        font-family: var(--vscode-editor-font-family);
        font-size: 0.92em;
        padding: 8px;
        border-radius: 6px;
        border: 1px solid var(--vscode-input-border);
        background: var(--vscode-input-background);
        color: var(--vscode-input-foreground);
      }

      textarea.md-input {
        min-height: 240px;
        resize: vertical;
      }

      .table-wrap {
        overflow-x: auto;
      }

      table {
        width: 100%;
        border-collapse: collapse;
        font-size: 0.92em;
      }

      th,
      td {
        text-align: left;
        padding: 6px 8px;
        border-bottom: 1px solid var(--escurel-border);
        vertical-align: top;
      }

      th {
        color: var(--escurel-muted);
        font-weight: 600;
        background: var(--vscode-sideBar-background);
      }

      .mono {
        font-family: var(--vscode-editor-font-family);
      }

      .muted {
        color: var(--escurel-muted);
      }

      .error-box {
        padding: 8px 10px;
        border-radius: 6px;
        border: 1px solid var(--vscode-errorForeground);
        color: var(--vscode-errorForeground);
        margin-bottom: 10px;
      }

      .toolbar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
        margin-bottom: 10px;
      }

      .query-form {
        display: grid;
        grid-template-columns: minmax(140px, 1fr) minmax(160px, 2fr) auto;
        gap: 8px;
        align-items: center;
        margin-bottom: 10px;
      }

      @container (max-width: 720px) {
        .query-form {
          grid-template-columns: minmax(0, 1fr);
        }
      }

      .preview-box {
        border: 1px solid var(--escurel-border);
        border-radius: 6px;
        padding: 10px;
        background: var(--vscode-editor-background);
      }

      .empty {
        padding: 16px;
        text-align: center;
        color: var(--escurel-muted);
      }

      .kv-list {
        display: grid;
        grid-template-columns: auto minmax(0, 1fr);
        gap: 4px 12px;
        margin: 0;
      }

      .kv-list dt {
        color: var(--escurel-muted);
        font-family: var(--vscode-editor-font-family);
      }

      .kv-list dd {
        margin: 0;
        word-break: break-word;
      }
    `]}willUpdate(e){e.has("defaultToolProfile")&&(this.toolProfile=this.defaultToolProfile??"all"),e.has("initialQueryRef")&&this.initialQueryRef&&this.queryRef!==this.initialQueryRef&&(this.queryRef=this.initialQueryRef),e.has("transport")&&this.transport&&(this.toolProfile=this.defaultToolProfile??"all")}updated(e){e.has("transport")&&this.transport?(this.loadedTabs.clear(),queueMicrotask(()=>void this.bootstrap())):e.has("activeTab")&&this.transport&&queueMicrotask(()=>void this.loadTab(this.activeTab));let t=this.visibleTabs();!(this.loading&&!this.caps)&&(this.activeTab==="markdown"||!!this.caps&&!t.some(s=>s.id===this.activeTab))&&!customElements.get("escurel-markdown-editor")&&Et().then(s=>{s&&this.requestUpdate()})}async bootstrap(){if(this.transport){this.loading=!0,this.error=void 0;try{this.caps=await hn(this.transport),await this.loadTab(this.activeTab)}catch(e){this.error=e instanceof Error?e.message:String(e)}finally{this.loading=!1}}}async loadTab(e,t=!1){if(this.transport&&!(!t&&this.loadedTabs.has(e))){this.error=void 0;try{if(e==="tools")this.tools=this.transport.listToolDescriptors?await this.transport.listToolDescriptors():(await this.transport.listTools()).map(n=>({name:n})),this.loadedTabs.add(e);else if(e==="agents"&&this.caps?.hasAgents){if(this.agents=this.transport.listAgents?await this.transport.listAgents():[],this.caps.isAdmin&&this.transport.usageReport)try{this.agentUsage=await this.transport.usageReport({group_by:["agent"],...Zl()}),this.agentUsageNotice=void 0}catch(n){this.agentUsage=void 0,this.agentUsageNotice=n instanceof Error?n.message:"Run metrics require admin access."}else this.agentUsage=void 0,this.agentUsageNotice="30d run and cost metrics require an admin sign-in.";this.loadedTabs.add(e)}else if(e==="runtimes"&&this.caps?.hasRuntimes){let n=this.transport.listRuntimes?await this.transport.listRuntimes():{runtimes:[]};this.runtimes=n.runtimes??[],this.loadedTabs.add(e)}else if(e==="backends"&&this.caps?.hasBackends){let[n,s,a]=await Promise.all([this.transport.listCredentials?.().catch(()=>({credentials:[]})),this.transport.listEndpoints?.().catch(()=>({endpoints:[]})),this.transport.listPacks?.().catch(()=>({packs:[]}))]);this.credentials=n?.credentials??[],this.endpoints=s?.endpoints??[],this.packs=a?.packs??[],this.loadedTabs.add(e)}else if(e==="webhooks"&&this.caps?.hasWebhooks){let n=await this.transport.listWebhookDeliveries?.(100);this.webhookConfigured=!!n?.configured,this.webhookDeliveries=n?.deliveries??[],this.loadedTabs.add(e)}}catch(n){this.error=n instanceof Error?n.message:String(n)}}}selectTab(e){this.activeTab=e}async validateWikilinks(e){if(!this.transport||!e.length)return;let t={...this.resolvedLinks};await Promise.all(e.map(async n=>{try{let s=await this.transport.resolve(n);t[n]=s.exists?"valid":"missing"}catch{t[n]="unchecked"}})),this.resolvedLinks=t}async runEndpointProbe(){if(this.transport?.validateEndpoints){this.probingEndpoints=!0;try{let e=await this.transport.validateEndpoints();this.endpointProbes=e.endpoints??[]}catch(e){this.error=e instanceof Error?e.message:String(e)}finally{this.probingEndpoints=!1}}}async runBindingProbe(){if(this.transport?.validateBindings){this.probingBindings=!0;try{let e=await this.transport.validateBindings();this.bindingProbes=e.bindings??[]}catch(e){this.error=e instanceof Error?e.message:String(e)}finally{this.probingBindings=!1}}}async runQueryInstance(){if(this.transport?.queryInstance){this.runningQuery=!0,this.queryError=void 0;try{let e=this.queryParamsText.trim()?JSON.parse(this.queryParamsText):{};if(!e||typeof e!="object"||Array.isArray(e))throw new Error("Parameters must be a JSON object.");let t={};for(let[n,s]of Object.entries(e))typeof s=="string"||typeof s=="number"||typeof s=="boolean"?t[n]=s:t[n]=JSON.stringify(s);this.queryResult=await this.transport.queryInstance({ref:this.queryRef.trim(),params:t})}catch(e){this.queryError=e instanceof Error?e.message:String(e)}finally{this.runningQuery=!1}}}visibleTabs(){let e=[{id:"markdown",label:"Markdown"},{id:"tools",label:"Tools"}];return this.caps?.hasAgents&&e.push({id:"agents",label:"Agents"}),this.caps?.hasRuntimes&&e.push({id:"runtimes",label:"Runtimes"}),this.caps?.hasBackends&&e.push({id:"backends",label:"Backends & Packs"}),this.caps?.hasWebhooks&&e.push({id:"webhooks",label:"Webhooks & Shadow"}),e}renderMarkdownTab(){let{entries:e,body:t}=Yl(this.markdownSource),{wikilinks:n,linkWarnings:s}=Xl(t);return o`
      <div class="grid-two">
        <div class="card">
          <h2>
            <span>Markdown Inspector</span>
            <button
              type="button"
              class="action secondary"
              data-action="validate-links"
              @click=${()=>void this.validateWikilinks(n)}
            >
              Validate wikilinks (${n.length})
            </button>
          </h2>
          ${customElements.get("escurel-markdown-editor")?o`<escurel-markdown-editor
                class="md-input-enhanced"
                .value=${this.markdownSource}
                .hidePreviewToggle=${!0}
                .pages=${[]}
                .placeholder=${"Paste a page's Markdown here to check its frontmatter and wikilinks."}
                @escurel-change=${a=>{this.markdownSource=a.detail.value}}
              ></escurel-markdown-editor>`:o`<textarea
                class="md-input"
                aria-label="Markdown source"
                placeholder="Paste a page's Markdown here to check its frontmatter and wikilinks."
                .value=${this.markdownSource}
                @input=${a=>{this.markdownSource=a.target.value}}
              ></textarea>`}
        </div>
        <div>
          <div class="card">
            <h3>Frontmatter (${e.length})</h3>
            ${e.length?o`<dl class="kv-list">
                  ${e.map(a=>o`<dt>${a.key}</dt><dd>${a.value}</dd>`)}
                </dl>`:o`<div class="muted">No frontmatter block detected.</div>`}
          </div>
          <div class="card">
            <h3>Wikilinks (${n.length})</h3>
            ${n.length?o`<div class="badge-row">
                  ${n.map(a=>{let l=this.resolvedLinks[a]??"unchecked";return o`<span class="badge mono ${l==="valid"?"ok":l==="missing"?"bad":""}">${a} · ${l}</span>`})}
                </div>`:o`<div class="muted">No wikilinks found.</div>`}
            ${s.map(a=>o`<div class="error-box">${a}</div>`)}
          </div>
          <div class="card">
            <h3>Preview</h3>
            <div class="preview-box md">${ee(t)}</div>
          </div>
        </div>
      </div>
    `}renderToolsTab(){let e=Ot(this.tools,"personal"),t=Ot(this.tools,"knowledge"),n=Ot(this.tools,this.toolProfile),s=n.filter(p=>(p.scope??"agent")!=="admin"),a=n.filter(p=>p.scope==="admin"),l=(p,h)=>o`
      <div class="card">
        <h2>
          <span>${p}</span>
          <span class="badge">${h.length}</span>
        </h2>
        ${h.length?o`<div class="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th>Tool</th>
                    <th>Safety Badges</th>
                    <th>Description</th>
                  </tr>
                </thead>
                <tbody>
                  ${h.map(u=>o`
                    <tr>
                      <td class="mono">${u.name}</td>
                      <td>
                        <div class="badge-row">
                          <span class="badge ${u.scope==="admin"?"admin":"accent"}"
                            >${u.scope??"agent"}</span
                          >
                          ${u.annotations?.readOnlyHint?o`<span class="badge ok">read-only</span>`:c}
                          ${u.annotations?.destructiveHint?o`<span class="badge bad">destructive</span>`:c}
                          ${u.annotations?.idempotentHint?o`<span class="badge">idempotent</span>`:c}
                          ${u._meta?.ui?.resourceUri?o`<span class="badge accent">mcp-app</span>`:c}
                        </div>
                      </td>
                      <td class="muted">${u.description??""}</td>
                    </tr>
                  `)}
                </tbody>
              </table>
            </div>`:o`<div class="muted">None exposed for this token.</div>`}
      </div>
    `,d=this.toolProfile==="personal"?"Compact surface AI clients receive via ?profile=personal.":this.toolProfile==="knowledge"?"Personal tools plus events, validation, blobs, and SQL queries.":"Every tool exposed by the active server.";return o`
      <div class="tool-profile-bar" role="group" aria-label="Tool profile filter">
        <div class="segmented">
          <button
            type="button"
            class="seg-btn"
            data-tool-profile="personal"
            aria-pressed=${this.toolProfile==="personal"?"true":"false"}
            @click=${()=>{this.toolProfile="personal"}}
          >
            Personal (Claude/Codex · ${e.length})
          </button>
          <button
            type="button"
            class="seg-btn"
            data-tool-profile="knowledge"
            aria-pressed=${this.toolProfile==="knowledge"?"true":"false"}
            @click=${()=>{this.toolProfile="knowledge"}}
          >
            Knowledge (${t.length})
          </button>
          <button
            type="button"
            class="seg-btn"
            data-tool-profile="all"
            aria-pressed=${this.toolProfile==="all"?"true":"false"}
            @click=${()=>{this.toolProfile="all"}}
          >
            All (${this.tools.length})
          </button>
        </div>
        <span class="tool-profile-hint">${d}</span>
      </div>
      ${l("Agent Scope Tools",s)}
      ${a.length?l("Admin Scope Tools",a):c}
    `}renderAgentsTab(){let e=new Map((this.agentUsage?.rows??[]).map(t=>[t.group.agent??"",t]));return o`
      <div class="card">
        <h2>
          <span>Agent Profiles</span>
          <span class="badge">${this.agents.length}</span>
        </h2>
        ${this.agentUsageNotice?o`<p class="muted">${this.agentUsageNotice}</p>`:c}
        ${this.agents.length?o`<div class="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th>Agent</th>
                    <th>Harness / Model</th>
                    <th>Skills</th>
                    <th>30d Runs</th>
                    <th>Cost (USD)</th>
                  </tr>
                </thead>
                <tbody>
                  ${this.agents.map(t=>{let n=String(t.frontmatter.id??t.page_id),s=String(t.frontmatter.harness??"default"),a=String(t.frontmatter.model??""),l=Array.isArray(t.frontmatter.skills)?t.frontmatter.skills.map(String).join(", "):"",d=e.get(`agent:${n}`);return o`
                      <tr>
                        <td class="mono">${n}</td>
                        <td>${[s,a].filter(Boolean).join(" \xB7 ")}</td>
                        <td class="mono">${l}</td>
                        <td>${d?`${d.runs} runs`:"\u2014"}</td>
                        <td>${d?`$${d.cost_usd.toFixed(2)}`:"\u2014"}</td>
                      </tr>
                    `})}
                </tbody>
              </table>
            </div>`:o`<div class="empty">No agent profiles configured.</div>`}
      </div>
    `}renderRuntimesTab(){return o`
      <div class="card">
        <h2>
          <span>Registered Runtimes</span>
          <button
            type="button"
            class="action secondary"
            @click=${()=>void this.loadTab("runtimes",!0)}
          >
            Refresh
          </button>
        </h2>
        ${this.runtimes.length?o`<div class="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th>Runner</th>
                    <th>Status</th>
                    <th>Harnesses</th>
                    <th>Labels</th>
                    <th>Active Runs</th>
                    ${this.caps?.isAdmin?o`<th>Version</th>`:c}
                  </tr>
                </thead>
                <tbody>
                  ${this.runtimes.map(e=>{let t=e.status==="online"?"ok":e.status==="stale"?"warn":"bad";return o`
                      <tr>
                        <td class="mono">${e.runner_id}</td>
                        <td><span class="badge ${t}">${e.status}</span></td>
                        <td>
                          <div class="badge-row">
                            ${e.harnesses.map(n=>o`<span class="badge ${n.available===!1?"bad":""}"
                                >${n.name}${n.version?` ${n.version}`:""}${n.available===!1?" (unavailable)":""}</span
                              >`)}
                          </div>
                        </td>
                        <td class="mono">${e.labels.join(", ")}</td>
                        <td>${e.live_runs}${e.max_concurrent?` / ${e.max_concurrent}`:""}</td>
                        ${this.caps?.isAdmin?o`<td class="mono">${e.version??"\u2014"}</td>`:c}
                      </tr>
                    `})}
                </tbody>
              </table>
            </div>`:o`<div class="empty">No runtimes reporting yet.</div>`}
      </div>
    `}renderBackendsTab(){let e=new Map(this.endpointProbes.map(a=>[a.name,a])),t=this.queryResult?.rows??[],n=t.slice(0,ui),s=this.queryResult?.schema?.map(a=>a.name)??(n[0]?Object.keys(n[0]):[]);return o`
      <div class="grid-two">
        <div class="card">
          <h3>
            <span>Credentials (names only)</span>
            <span class="badge admin">admin</span>
          </h3>
          ${this.credentials.length?o`<table>
                <thead><tr><th>Name</th><th>Connector</th><th>Created By</th></tr></thead>
                <tbody>
                  ${this.credentials.map(a=>o`<tr>
                      <td class="mono">${a.name}</td>
                      <td><span class="badge">${a.connector}</span></td>
                      <td class="muted">${a.created_by??"\u2014"}</td>
                    </tr>`)}
                </tbody>
              </table>`:o`<div class="muted">No credentials registered.</div>`}
        </div>

        <div class="card">
          <h3>
            <span>Subscribed Skill Packs</span>
            <span class="badge">${this.packs.length}</span>
          </h3>
          ${this.packs.length?o`<table>
                <thead><tr><th>Pack</th><th>Version</th><th>Hash</th></tr></thead>
                <tbody>
                  ${this.packs.map(a=>o`<tr>
                      <td class="mono">${a.pack_id}</td>
                      <td>${a.version}</td>
                      <td class="mono muted">${a.content_hash??"\u2014"}</td>
                    </tr>`)}
                </tbody>
              </table>`:o`<div class="muted">No packs subscribed.</div>`}
        </div>
      </div>

      <div class="card">
        <h3>
          <span>Remote OpenAPI / MCP Endpoints</span>
          <button
            type="button"
            class="action secondary"
            data-action="probe-endpoints"
            ?disabled=${this.probingEndpoints}
            @click=${()=>void this.runEndpointProbe()}
          >
            ${this.probingEndpoints?"Probing\u2026":"Probe endpoints"}
          </button>
        </h3>
        ${this.endpoints.length?o`<div class="table-wrap">
              <table>
                <thead><tr><th>Name</th><th>Kind</th><th>Base URL</th><th>Auth</th><th>Probe</th></tr></thead>
                <tbody>
                  ${this.endpoints.map(a=>{let l=e.get(a.name);return o`<tr>
                      <td class="mono">${a.name}</td>
                      <td><span class="badge">${a.kind}</span></td>
                      <td class="mono">${a.base_url}</td>
                      <td>${a.auth_scheme}${a.secret_kind?` (${a.secret_kind})`:""}</td>
                      <td>
                        ${l?o`<span class="badge ${l.status==="ok"?"ok":"bad"}"
                              >${l.status}${l.detail?` \xB7 ${l.detail}`:""}</span
                            >`:o`<span class="muted">not probed</span>`}
                      </td>
                    </tr>`})}
                </tbody>
              </table>
            </div>`:o`<div class="muted">No remote endpoints registered.</div>`}
      </div>

      <div class="card">
        <h3>
          <span>SQL View Binding Drift</span>
          <button
            type="button"
            class="action secondary"
            data-action="probe-bindings"
            ?disabled=${this.probingBindings}
            @click=${()=>void this.runBindingProbe()}
          >
            ${this.probingBindings?"Checking\u2026":"Validate bindings"}
          </button>
        </h3>
        ${this.bindingProbes.length?o`<div class="table-wrap">
              <table>
                <thead><tr><th>Page</th><th>View</th><th>Status</th><th>Detail</th></tr></thead>
                <tbody>
                  ${this.bindingProbes.map(a=>o`<tr>
                      <td class="mono">${a.page_id}</td>
                      <td class="mono">${a.view}</td>
                      <td><span class="badge ${a.status==="ok"?"ok":"warn"}">${a.status}</span></td>
                      <td class="muted">${a.detail??""}</td>
                    </tr>`)}
                </tbody>
              </table>
            </div>`:o`<div class="muted">Click "Validate bindings" to check SQL view schema health.</div>`}
      </div>

      <div class="card">
        <h3><span>Query Instance Runner</span><span class="badge">max ${ui} rows</span></h3>
        <div class="query-form">
          <input
            class="field mono"
            aria-label="Query reference"
            placeholder="query reference"
            .value=${this.queryRef}
            @input=${a=>{this.queryRef=a.target.value}}
          />
          <input
            class="field mono"
            aria-label="Query parameters JSON"
            placeholder="{}"
            .value=${this.queryParamsText}
            @input=${a=>{this.queryParamsText=a.target.value}}
          />
          <button
            type="button"
            class="action"
            data-action="run-query"
            ?disabled=${this.runningQuery}
            @click=${()=>void this.runQueryInstance()}
          >
            ${this.runningQuery?"Running\u2026":"Run query"}
          </button>
        </div>
        ${this.queryError?o`<div class="error-box">${this.queryError}</div>`:c}
        ${this.queryResult?o`<div class="table-wrap">
              <table>
                <thead>
                  <tr>
                    ${s.map(a=>o`<th class="mono">${a}</th>`)}
                  </tr>
                </thead>
                <tbody>
                  ${n.map(a=>o`<tr>
                      ${s.map(l=>o`<td class="mono">${String(a[l]??"")}</td>`)}
                    </tr>`)}
                </tbody>
              </table>
              ${t.length>ui||this.queryResult.truncated?o`<div class="muted">
                    Showing ${n.length} of ${t.length} rows (truncated for display).
                  </div>`:c}
            </div>`:c}
      </div>
    `}renderWebhooksTab(){return o`
      <div class="card">
        <h2>
          <span>Outbound Webhook Deliveries</span>
          <span class="badge ${this.webhookConfigured?"ok":"warn"}"
            >${this.webhookConfigured?"configured":"not configured"}</span
          >
        </h2>
        ${this.webhookDeliveries.length?o`<div class="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th>Event ID</th>
                    <th>Timestamp</th>
                    <th>Status</th>
                    <th>HTTP</th>
                    <th>Detail</th>
                  </tr>
                </thead>
                <tbody>
                  ${this.webhookDeliveries.map(e=>o`<tr>
                      <td class="mono">${e.event_id}</td>
                      <td class="mono muted">${Jl(e.at_ms)}</td>
                      <td><span class="badge ${e.ok?"ok":"bad"}">${e.ok?"ok":"failed"}</span></td>
                      <td class="mono">${e.http_status??"\u2014"}</td>
                      <td class="muted">${e.error??""}</td>
                    </tr>`)}
                </tbody>
              </table>
            </div>`:o`<div class="empty">No webhook deliveries recorded yet.</div>`}
      </div>
      <div class="card">
        <h3><span>Shadow & Remote Backend Metadata</span><span class="badge">read-only</span></h3>
        <dl class="kv-list">
          <dt>Subject</dt>
          <dd class="mono">${this.caps?.subject??"local"}</dd>
          <dt>Tenant</dt>
          <dd class="mono">${this.caps?.tenant??"default"}</dd>
          <dt>Admin</dt>
          <dd>${this.caps?.isAdmin?"yes":"no"}</dd>
          <dt>Available Tools</dt>
          <dd>${this.caps?.availableTools.length??0}</dd>
        </dl>
      </div>
    `}render(){let e=this.visibleTabs(),t=e.some(n=>n.id===this.activeTab)?this.activeTab:"markdown";return o`
      <header class="shell-header">
        <div class="brand">
          <span>Escurel Inspector</span>
          ${this.caps?.isAdmin?o`<span class="badge admin">admin</span>`:o`<span class="badge">solo</span>`}
        </div>
        <div class="meta" title=${[this.caps?.subject??"offline",this.caps?.tenant].filter(Boolean).join(" \xB7 ")}>
          <span class="meta-subject mono">${this.caps?.subject??"offline"}</span>
          ${this.caps?.tenant?o`<span class="meta-tenant">· ${this.caps.tenant}</span>`:c}
        </div>
      </header>
      <nav class="tabs" role="tablist" aria-label="Inspector views">
        ${e.map(n=>o`<button
            type="button"
            role="tab"
            class="tab"
            data-tab=${n.id}
            aria-selected=${t===n.id?"true":"false"}
            @click=${()=>this.selectTab(n.id)}
          >
            ${n.label}
          </button>`)}
      </nav>
      <main class="shell-body">
        ${this.error?o`<div class="error-box">${this.error}</div>`:c}
        ${this.loading&&!this.caps?o`<div class="empty">Loading capabilities…</div>`:t==="markdown"?this.renderMarkdownTab():t==="tools"?this.renderToolsTab():t==="agents"?this.renderAgentsTab():t==="runtimes"?this.renderRuntimesTab():t==="backends"?this.renderBackendsTab():this.renderWebhooksTab()}
      </main>
    `}};g([w({attribute:!1})],j.prototype,"transport",2),g([w({type:String})],j.prototype,"activeTab",2),g([w({type:String})],j.prototype,"markdownSource",2),g([w({type:String})],j.prototype,"initialQueryRef",2),g([w({type:String})],j.prototype,"defaultToolProfile",2),g([v()],j.prototype,"caps",2),g([v()],j.prototype,"loading",2),g([v()],j.prototype,"error",2),g([v()],j.prototype,"resolvedLinks",2),g([v()],j.prototype,"tools",2),g([v()],j.prototype,"toolProfile",2),g([v()],j.prototype,"agents",2),g([v()],j.prototype,"agentUsage",2),g([v()],j.prototype,"agentUsageNotice",2),g([v()],j.prototype,"runtimes",2),g([v()],j.prototype,"credentials",2),g([v()],j.prototype,"endpoints",2),g([v()],j.prototype,"endpointProbes",2),g([v()],j.prototype,"bindingProbes",2),g([v()],j.prototype,"packs",2),g([v()],j.prototype,"queryRef",2),g([v()],j.prototype,"queryParamsText",2),g([v()],j.prototype,"queryResult",2),g([v()],j.prototype,"queryError",2),g([v()],j.prototype,"probingEndpoints",2),g([v()],j.prototype,"probingBindings",2),g([v()],j.prototype,"runningQuery",2),g([v()],j.prototype,"webhookConfigured",2),g([v()],j.prototype,"webhookDeliveries",2);customElements.get("escurel-inspector-shell")||customElements.define("escurel-inspector-shell",j);var te=class extends L{constructor(){super(...arguments);this.open=!1;this.skill="";this.pageId="";this.mode="run";this.skills=[];this.compactMobile=!1;this.selectedSkill="";this.selectedPageId="";this.selectedMode="run";this.targetSelection={};this.titleInput="";this.bodyInput="";this.pageSuggestions=[];this.loadedSuggestionsSkill="";this.submitting=!1;this.errorMessage=""}static{this.styles=[N,B`
      :host {
        display: none;
      }
      :host([open]) {
        display: contents;
      }
      dialog::backdrop {
        background: rgba(15, 23, 42, 0.48);
        backdrop-filter: blur(2px);
      }
      :host([compact-mobile]) .close-btn {
        width: 48px;
        height: 48px;
        font-size: 22px;
        border-radius: 999px;
        border: 1px solid var(--escurel-border);
      }
      :host([compact-mobile]) button,
      :host([compact-mobile]) input,
      :host([compact-mobile]) select {
        min-height: 48px;
      }
      .dialog {
        width: min(460px, calc(100vw - 32px));
        max-height: calc(100vh - 32px);
        overflow: auto;
        background: var(--vscode-editor-background, #ffffff);
        color: var(--vscode-foreground, #0f172a);
        border: 1px solid var(--escurel-border);
        border-radius: 11px;
        box-shadow: 0 18px 48px color-mix(in srgb, var(--vscode-foreground, #0f172a) 18%, transparent);
        padding: 16px 18px;
        box-sizing: border-box;
        display: flex;
        flex-direction: column;
        gap: 12px;
      }
      .header {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 12px;
      }
      .header h2 {
        margin: 0;
        font-size: 1.05em;
        font-weight: 600;
      }
      .close-btn {
        width: 26px;
        height: 26px;
        padding: 0;
        border: none;
        border-radius: 6px;
        background: transparent;
        color: var(--escurel-muted);
        font-size: 16px;
        line-height: 1;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        cursor: pointer;
      }
      .close-btn:hover {
        background: var(--vscode-list-hoverBackground, #f1f5f9);
        color: var(--vscode-foreground, #0f172a);
      }
      .form-grid {
        display: grid;
        grid-template-columns: 64px minmax(0, 1fr);
        gap: 10px 10px;
        align-items: center;
      }
      .form-grid > label {
        font-size: 0.86em;
        font-weight: 500;
        color: var(--escurel-muted);
        white-space: nowrap;
      }
      .form-grid .target-label {
        align-self: start;
        padding-top: 6px;
      }
      input[type='text'],
      select,
      textarea {
        font: inherit;
        padding: 6px 8px;
        border-radius: 6px;
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        background: var(--vscode-input-background, #ffffff);
        color: var(--vscode-input-foreground, #0f172a);
        box-sizing: border-box;
        width: 100%;
      }
      input[type='text']:focus-visible,
      select:focus-visible,
      textarea:focus-visible {
        outline: 2px solid color-mix(in srgb, var(--vscode-focusBorder, #0b4f4a) 35%, transparent);
        outline-offset: 0;
        border-color: var(--vscode-focusBorder, #0b4f4a);
      }
      textarea {
        min-height: 64px;
        resize: vertical;
      }
      .segmented {
        display: inline-grid;
        grid-template-columns: 1fr 1fr;
        padding: 2px;
        border-radius: 7px;
        background: var(--vscode-sideBar-background, #f8fafc);
        border: 1px solid var(--escurel-border);
        width: 100%;
        box-sizing: border-box;
      }
      .segmented button {
        border: 1px solid transparent;
        background: transparent;
        color: var(--escurel-muted);
        font-size: 0.9em;
        font-weight: 500;
        padding: 4px 10px;
        border-radius: 5px;
        cursor: pointer;
      }
      .segmented button[aria-pressed='true'] {
        background: var(--vscode-editor-background, #ffffff);
        border-color: var(--escurel-border);
        color: var(--vscode-foreground, #0f172a);
        font-weight: 600;
        box-shadow: 0 1px 2px color-mix(in srgb, #0f172a 7%, transparent);
      }
      details.note-disclosure {
        border-top: 1px solid var(--escurel-border);
        padding-top: 8px;
      }
      details.note-disclosure > summary {
        cursor: pointer;
        font-size: 0.86em;
        color: var(--escurel-muted);
        user-select: none;
      }
      .note-fields {
        margin-top: 8px;
        display: flex;
        flex-direction: column;
        gap: 8px;
      }
      .note-field {
        display: flex;
        flex-direction: column;
        gap: 4px;
      }
      .note-field label {
        font-size: 0.8em;
        font-weight: 500;
        color: var(--escurel-muted);
      }
      .banner {
        padding: 8px 10px;
        border-radius: 6px;
        border: 1px solid var(--escurel-border);
        font-size: 0.88em;
      }
      .banner.error {
        color: var(--vscode-errorForeground);
        background: color-mix(in srgb, currentColor 10%, transparent);
        border-color: color-mix(in srgb, currentColor 32%, transparent);
      }
      .banner.ok {
        color: var(--vscode-charts-green);
        background: color-mix(in srgb, currentColor 10%, transparent);
        border-color: color-mix(in srgb, currentColor 32%, transparent);
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
      }
      .footer {
        display: flex;
        justify-content: flex-end;
        gap: 8px;
        border-top: 1px solid var(--escurel-border);
        padding-top: 10px;
      }
      button {
        font: inherit;
        padding: 5px 12px;
        border-radius: 6px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-button-secondaryBackground);
        color: var(--vscode-button-secondaryForeground);
        cursor: pointer;
      }
      button.primary {
        background: var(--vscode-button-background);
        color: var(--vscode-button-foreground);
        border-color: transparent;
        font-weight: 500;
      }
      button.link {
        background: none;
        border: none;
        padding: 0;
        color: var(--vscode-textLink-foreground);
        text-decoration: underline;
      }
      button:disabled {
        opacity: 0.55;
        cursor: not-allowed;
      }
    `]}get effectiveRuntimes(){return this.loadedRuntimes??this.runtimes??[]}get activeSkillObj(){return this.skills.find(e=>e.id===this.selectedSkill)}willUpdate(e){e.has("open")&&this.open&&(this.pendingEventId=void 0,this.selectedSkill=this.skill,this.selectedPageId=this.pageId,this.selectedMode=this.mode,this.targetSelection={},this.errorMessage="",this.confirmation=void 0,this.titleInput="",this.bodyInput="",this.loadedRuntimes=void 0,this.transport?.listRuntimes&&this.refreshRuntimes()),e.has("open")&&!this.open&&(this.pendingEventId=void 0),e.has("skill")&&this.open&&(this.selectedSkill=this.skill,this.pendingEventId=void 0),e.has("pageId")&&this.open&&(this.selectedPageId=this.pageId,this.pendingEventId=void 0),e.has("mode")&&this.open&&(this.selectedMode=this.mode,this.pendingEventId=void 0)}async refreshRuntimes(){if(this.transport?.listRuntimes)try{let e=await this.transport.listRuntimes();this.loadedRuntimes=e.runtimes??[]}catch{this.loadedRuntimes=this.runtimes??[]}}disconnectedCallback(){let e=this.renderRoot.querySelector("dialog");e?.open&&e.close(),super.disconnectedCallback()}updated(e){if(e.has("open")){if(this.open){this.opener=ed();let t=this.renderRoot.querySelector("dialog");t&&!t.open&&t.showModal(),this.renderRoot.querySelector("#trigger-skill")?.focus()}else if(this.opener){let t=this.opener;this.opener=void 0,t.isConnected&&t.getClientRects().length>0&&t.focus()}}}close(){let e=this.renderRoot.querySelector("dialog");e?.open&&e.close(),this.pendingEventId=void 0,this.open&&(this.open=!1,this.dispatchEvent(new CustomEvent("escurel-close",{bubbles:!0,composed:!0})))}onDialogClick(e){let t=e.currentTarget;if(e.target!==t)return;let n=t.getBoundingClientRect();e.clientX>=n.left&&e.clientX<=n.right&&e.clientY>=n.top&&e.clientY<=n.bottom||this.close()}emitStartRunner(){this.opener=void 0,this.close(),this.dispatchEvent(new CustomEvent("escurel-start-runner",{bubbles:!0,composed:!0}))}emitJumpToRun(){let e=this.confirmation;e&&(this.opener=void 0,this.close(),this.dispatchEvent(new CustomEvent("escurel-open-run",{detail:{eventId:e.eventId,...e.runId?{runId:e.runId}:{},skill:e.skill,...e.pageId?{pageId:e.pageId}:{}},bubbles:!0,composed:!0})))}async submit(){if(this.submitting)return;if(!this.transport?.captureEvent){this.errorMessage="This transport does not support capturing trigger events.";return}let e=this.selectedSkill.trim();if(!e){this.errorMessage="Choose a skill to run.";return}let t=le(this.activeSkillObj,this.targetSelection,this.effectiveRuntimes);if(t.ctaMode==="disabled"){this.errorMessage=t.detail||t.summary;return}this.pendingEventId||(this.pendingEventId=`mob_${Date.now().toString(36)}_${Math.random().toString(36).slice(2,10)}`),this.submitting=!0,this.errorMessage="";try{let n=at({skill:e,eventId:this.pendingEventId,...this.selectedPageId.trim()?{pageId:this.selectedPageId.trim()}:{},mode:this.selectedMode,...this.targetSelection.harness?{harness:this.targetSelection.harness}:{},...this.targetSelection.model?{model:this.targetSelection.model}:{},...this.targetSelection.thinking?{thinking:this.targetSelection.thinking}:{},...this.targetSelection.runnerId?{runnerId:this.targetSelection.runnerId}:{},...t.pinnedRunnerLabel?{runnerLabel:t.pinnedRunnerLabel}:{},...this.titleInput.trim()?{title:this.titleInput.trim()}:{},...this.bodyInput.trim()?{body:this.bodyInput.trim()}:{}}),s=await this.transport.captureEvent(n);this.pendingEventId=void 0;let a=this.selectedPageId.trim(),l=this.activeSkillObj?.title?.trim()||e,d=this.titleInput.trim()||this.pageSuggestions.find(h=>h.pageId===a)?.label||(a?q(a):""),p=d?`${l} \u2014 ${d}`:l;this.confirmation={eventId:s.event_id,...s.run_id?{runId:s.run_id}:{},skill:e,pageId:a,label:p},this.dispatchEvent(new CustomEvent("escurel-triggered",{detail:{eventId:s.event_id,...s.run_id?{runId:s.run_id}:{},skill:e,mode:this.selectedMode,harness:this.targetSelection.harness||void 0,model:this.targetSelection.model||void 0,thinking:this.targetSelection.thinking||void 0,runnerId:this.targetSelection.runnerId||void 0},bubbles:!0,composed:!0}))}catch(n){this.errorMessage=n instanceof Error?n.message:String(n)}finally{this.submitting=!1}}render(){if(!this.open)return c;let e=le(this.activeSkillObj,this.targetSelection,this.effectiveRuntimes),t=this.submitting?o`<span class="escurel-spinner" aria-hidden="true"></span>Queuing…`:e.ctaMode==="queue"?this.selectedMode==="plan"?"Queue Plan":"Queue":this.selectedMode==="plan"?"Make Plan":this.compactMobile?"Start":"Run";return this.selectedSkill&&this.loadedSuggestionsSkill!==this.selectedSkill&&queueMicrotask(()=>{let n=this.selectedSkill;!this.transport?.listInstances||!n||this.loadedSuggestionsSkill===n||(this.loadedSuggestionsSkill=n,this.transport.listInstances(n).then(s=>{this.loadedSuggestionsSkill===n&&(this.pageSuggestions=(s.instances??[]).slice(0,50).map(a=>({pageId:a.page_id,label:typeof a.frontmatter?.title=="string"&&a.frontmatter.title.trim()||typeof a.frontmatter?.name=="string"&&a.frontmatter.name.trim()||a.page_id.replace(/\\/g,"/").split("/").pop()?.replace(/\.md$/i,"")||a.page_id})))}).catch(()=>{this.loadedSuggestionsSkill===n&&(this.pageSuggestions=[])}))}),o`
      <dialog
        class="dialog"
        aria-labelledby="trigger-title"
        @click=${this.onDialogClick}
        @cancel=${n=>{n.preventDefault(),this.close()}}
      >
        <div class="header">
          <h2 id="trigger-title">${this.compactMobile?"Start task":"Run Skill"}</h2>
          <button
            type="button"
            class="close-btn"
            data-action="close"
            aria-label="Close"
            @click=${()=>this.close()}
          >
            ×
          </button>
        </div>

        <div class="form-grid">
          <label for="trigger-skill">Skill</label>
          ${this.skills.length?o`<select
                id="trigger-skill"
                name="skill"
                .value=${this.selectedSkill}
                @change=${n=>{this.selectedSkill=n.target.value,this.pendingEventId=void 0}}
              >
                <option value="" ?selected=${this.selectedSkill===""}>Select a skill…</option>
                ${this.selectedSkill&&!this.skills.some(n=>n.id===this.selectedSkill)?o`<option value=${this.selectedSkill} ?selected=${!0}>
                      ${this.selectedSkill}
                    </option>`:c}
                ${this.skills.map(n=>o`<option value=${n.id} ?selected=${n.id===this.selectedSkill}>
                      ${n.title??n.id}
                    </option>`)}
              </select>`:o`<input
                id="trigger-skill"
                name="skill"
                type="text"
                placeholder="vendor"
                .value=${this.selectedSkill}
                @input=${n=>{this.selectedSkill=n.target.value,this.pendingEventId=void 0}}
              />`}

          <label for="trigger-page">Record</label>
          <div>
            <input
              id="trigger-page"
              name="pageId"
              type="text"
              list="trigger-page-options"
              placeholder="Choose a record (optional)"
              .value=${this.selectedPageId}
              @input=${n=>{this.selectedPageId=n.target.value,this.pendingEventId=void 0}}
            />
            ${this.pageSuggestions.length?o`<datalist id="trigger-page-options">
                  ${this.pageSuggestions.map(n=>o`<option value=${n.pageId}>${n.label}</option>`)}
                </datalist>`:c}
          </div>

          <label>Mode</label>
          <div class="segmented" role="group" aria-label="Execution mode">
            <button
              type="button"
              data-mode="run"
              aria-pressed=${this.selectedMode==="run"?"true":"false"}
              @click=${()=>{this.selectedMode!=="run"&&(this.pendingEventId=void 0),this.selectedMode="run"}}
            >
              Run
            </button>
            <button
              type="button"
              data-mode="plan"
              aria-pressed=${this.selectedMode==="plan"?"true":"false"}
              @click=${()=>{this.selectedMode!=="plan"&&(this.pendingEventId=void 0),this.selectedMode="plan"}}
            >
              Plan
            </button>
          </div>

          <label class="target-label">Target</label>
          <escurel-run-target
            .skill=${this.activeSkillObj}
            .runtimes=${this.effectiveRuntimes}
            .selection=${this.targetSelection}
            .hideStartRunner=${this.compactMobile}
            @escurel-target-change=${n=>{this.targetSelection=n.detail.selection,this.pendingEventId=void 0}}
            @escurel-start-runner=${n=>{n.stopPropagation(),this.emitStartRunner()}}
          ></escurel-run-target>
        </div>

        <details class="note-disclosure">
          <summary>Add note or custom title</summary>
          <div class="note-fields">
            <div class="note-field">
              <label for="trigger-title-input">Event title (optional)</label>
              <input
                id="trigger-title-input"
                name="title"
                type="text"
                placeholder="Defaults to target record"
                .value=${this.titleInput}
                @input=${n=>{this.titleInput=n.target.value,this.pendingEventId=void 0}}
              />
            </div>
            <div class="note-field">
              <label for="trigger-body-input">Note / instructions (optional)</label>
              <textarea
                id="trigger-body-input"
                name="body"
                placeholder="Optional context for the agent…"
                .value=${this.bodyInput}
                @input=${n=>{this.bodyInput=n.target.value,this.pendingEventId=void 0}}
              ></textarea>
            </div>
          </div>
        </details>

        ${this.errorMessage?o`<div class="banner error" role="alert">${this.errorMessage}</div>`:c}

        ${this.confirmation?o`<div class="banner ok" role="status" data-event-id=${this.confirmation.eventId}>
              <span title=${this.confirmation.eventId}>Queued <strong>${this.confirmation.label}</strong>.</span>
              <button
                type="button"
                class="link"
                data-action="jump-run"
                @click=${()=>this.emitJumpToRun()}
              >
                Jump to run →
              </button>
            </div>`:c}

        <div class="footer">
          <button type="button" @click=${()=>this.close()}>Cancel</button>
          <button
            type="button"
            class=${e.ctaMode==="queue"?"":"primary"}
            data-action="submit"
            ?disabled=${this.submitting||e.ctaMode==="disabled"}
            @click=${()=>void this.submit()}
          >
            ${t}
          </button>
        </div>
      </dialog>
    `}};g([w({type:Boolean,reflect:!0})],te.prototype,"open",2),g([w({attribute:!1})],te.prototype,"transport",2),g([w({type:String})],te.prototype,"skill",2),g([w({type:String})],te.prototype,"pageId",2),g([w({type:String})],te.prototype,"mode",2),g([w({attribute:!1})],te.prototype,"skills",2),g([w({attribute:!1})],te.prototype,"runtimes",2),g([w({type:Boolean,attribute:"compact-mobile",reflect:!0})],te.prototype,"compactMobile",2),g([v()],te.prototype,"loadedRuntimes",2),g([v()],te.prototype,"selectedSkill",2),g([v()],te.prototype,"selectedPageId",2),g([v()],te.prototype,"selectedMode",2),g([v()],te.prototype,"targetSelection",2),g([v()],te.prototype,"titleInput",2),g([v()],te.prototype,"bodyInput",2),g([v()],te.prototype,"pageSuggestions",2),g([v()],te.prototype,"submitting",2),g([v()],te.prototype,"errorMessage",2),g([v()],te.prototype,"confirmation",2);function ed(){let r=document.activeElement;for(;r?.shadowRoot?.activeElement;)r=r.shadowRoot.activeElement;return r instanceof HTMLElement&&r!==document.body?r:void 0}customElements.get("escurel-trigger-dialog")||customElements.define("escurel-trigger-dialog",te);function pi(r){return r.length>6?r.slice(-6):r}function Ws(r,i){return i==="failed"||i==="dead_letter"||i==="error"?"failed":r==="run"?"run":r==="event"?"event":"neutral"}function td(r){switch(r.trim().toLowerCase()){case"running":return[{action:"cancel",label:"Cancel run",hint:"Stops the run. Work already done is kept.",enabled:!0}];case"planned":return[{action:"approve",label:"Approve plan",hint:"Runs the plan the agent wrote.",enabled:!0}];case"failed":return[{action:"retry",label:"Retry",hint:"Starts a new run. This attempt stays in history.",enabled:!0}];case"dead_letter":return[{action:"retry",label:"Retry",hint:"Starts a new run. This attempt stays in history.",enabled:!0},{action:"requeue",label:"Requeue",hint:"Puts the original event back in the queue.",enabled:!0}];case"cancelled":return[{action:"retry",label:"Retry",hint:"Starts a new run. This attempt stays in history.",enabled:!0}];default:return[]}}function rd(r){for(let i of r){let e=i.provenance?.manual;if(typeof e?.harness=="string"&&e.harness.trim())return e.harness.trim()}}function id(r,i){if(typeof r?.skill=="string"&&r.skill.trim()&&!r.skill.startsWith("escurel:"))return r.skill.trim();for(let e of i){let t=e.provenance?.runner;if(typeof t?.skill=="string"&&t.skill.trim()&&!t.skill.startsWith("escurel:"))return t.skill.trim()}for(let e of i)if(e.label_skill&&!e.label_skill.startsWith("escurel:"))return e.label_skill}function hi(r){let i=new Map;for(let t of r)i.set(t.id,t);let e=new Map;for(let t of r){if(t.type!=="event")continue;let n=typeof t.approved_plan_run_id=="string"&&t.approved_plan_run_id.trim()?t.approved_plan_run_id.trim():void 0;if(!n)continue;let s=r.find(a=>a.type==="run"&&(a.parent===t.id||a.approved_plan_run_id===n));e.set(n,{approvalEventId:t.id,...s?{executingRunId:s.id}:{}})}for(let t of r){if(t.type!=="run")continue;let n=typeof t.approved_plan_run_id=="string"&&t.approved_plan_run_id.trim()?t.approved_plan_run_id.trim():void 0;if(!n)continue;let s=e.get(n);s?s.executingRunId||(s.executingRunId=t.id):e.set(n,{approvalEventId:t.parent??"",executingRunId:t.id})}return e}function nd(r,i,e,t=[]){let n=e.find(y=>y.id===r&&y.type==="run"),s=zn(n,i),a=hi(e),l=s.status.trim().toLowerCase()==="planned"&&a.has(r),d=id(n,i),p=s.harness??rd(i),h=s.runnerId?t.find(y=>y.runner_id===s.runnerId):void 0,u=h?bt(h):void 0,f=ot(t),m=nn({status:s.status,harness:p,heldBy:f.harnesses.length?{harnesses:f.harnesses}:void 0}),x=s.startedAt??xe(i.find(y=>y.title==="run-started")?.at)??xe(n?.at)??s.attempts[0]?.startedAt,k=s.finishedAt??xe(i.find(y=>y.title==="run-finished")?.at);return{...s,runId:r,...d?{skill:d}:{},...p?{harness:p}:{},...u?{runnerDisplayName:u}:{},...x?{startedAt:x}:{},...k?{finishedAt:k}:{},controls:l?[]:td(s.status),...m?{steer:m}:{}}}function qs(r){return r==="run"?"run":r==="changeset"?"changeset":r==="draft"?"draft":"event"}function sd(r,i,e){return r==="run"?{open:"run",runId:i.id}:r==="draft"?{open:"review",draftId:i.id}:r==="changeset"?{open:"review",changesetId:i.id}:{open:"thread",rootEventId:e}}var js={event:"Event",run:"Run",changeset:"Changeset",draft:"Draft"};function od(r,i,e,t){return typeof i.title=="string"&&i.title.trim()?i.title:r==="run"?`${e??"Run"} \xB7 ${pi(i.id)}`:t?q(t):r==="event"?i.id:`${js[r]} \xB7 ${pi(i.id)}`}function ad(r,i,e=new Set){let t=hi(i),n=new Map;for(let $ of i)n.set($.id,$);let s=new Map;for(let $ of i){if($.type!=="draft")continue;let R=[$.target_page_id,$.produced_instance].find(O=>typeof O=="string"&&O.trim()!=="");if(!R)continue;let P;if(typeof $.run_id=="string"&&$.run_id.trim())P=$.run_id.trim();else if($.parent){let O=n.get($.parent);O?.type==="run"?P=O.id:O?.type==="changeset"&&(typeof O.run_id=="string"&&O.run_id.trim()?P=O.run_id.trim():O.parent&&n.get(O.parent)?.type==="run"&&(P=O.parent))}if(P){let O=s.get(P)??new Set;O.add(R),s.set(P,O)}}let a=[...i];for(let $ of i){if($.type!=="run"||($.state??"").toLowerCase()!=="processed")continue;let R=typeof $.produced_instance=="string"&&$.produced_instance.trim()?$.produced_instance.trim():void 0;R&&(s.get($.id)?.has(R)||a.push({id:`page:${$.id}:${R}`,type:"draft",parent:$.id,state:"promoted",title:q(R),skill:nt(R),target_page_id:R,produced_instance:R,_synthetic_page:!0}))}let l=new Map;for(let $ of a)l.set($.id,$);let d=new Map;for(let $ of a){let R=$.parent&&l.has($.parent)?$.parent:null;if(R){let P=d.get(R)??[];P.push($.id),d.set(R,P)}}let p=new Map,h=($,R=new Set)=>{if(p.has($))return p.get($);if(R.has($))return 0;R.add($);let P=l.get($)?.parent,O=P&&l.has(P)?h(P,R)+1:0;return p.set($,O),O},u=$=>{let R=new Set([$]),P=l.get($)?.parent;for(;P&&l.has(P)&&!R.has(P);){if(e.has(P))return!0;R.add(P),P=l.get(P)?.parent}return!1},f=$=>{let R=l.get($);if(R&&qs(R.type)==="run"){let P=(R.state??"").toLowerCase();return P==="running"?"claimed":t.has($)||["processed","done","succeeded","failed","dead_letter","cancelled","approved"].includes(P)?"processed":void 0}},m=($,R=new Set)=>{if(R.has($))return;R.add($);let P=d.get($)??[];for(let O of P){let Z=f(O);if(Z==="processed")return"processed";let S=m(O,R);if(S==="processed")return"processed";if(Z==="claimed"||S==="claimed")return"claimed"}},x=a.map($=>{let R=qs($.type),P=$.parent&&l.has($.parent)?$.parent:null,O=d.get($.id)??[],Z=$._synthetic_page===!0,S=[$.produced_instance,$.instance_page_id,$.target_page_id].find(ae=>typeof ae=="string"&&ae.trim()!==""),Q=typeof $.skill=="string"&&$.skill.trim()?$.skill.trim():typeof $.label_skill=="string"&&$.label_skill.trim()?$.label_skill.trim():S&&R==="draft"?nt(S):void 0,ge=od(R,$,Q,S),ke=[];if(Z)ke.push("Applied directly");else{Q&&!ge.startsWith(Q)&&ke.push(Q);let ae=de($.at??$.started_at??$.created_at);ae&&ke.push(ae)}let ie=$.state??null;if(R==="run"&&(ie??"").toLowerCase()==="planned"&&t.has($.id))ie="approved";else if(R==="event"&&(!ie||["inbox","waiting","queued"].includes(ie.toLowerCase()))){let ae=m($.id);ae==="processed"?ie="processed":ae==="claimed"&&(ie="claimed")}let gt=P!==null&&l.get(P)?.type==="changeset",Ye=Ls(R,ie,gt),Xe=Ye?"needs-you":Z?"normal":Fs(R,ie),We=O.map(ae=>l.get(ae)).filter(ae=>ae?.type==="draft"),Lt=typeof $.drafts=="number"?$.drafts:We.length,mi=R==="changeset"?{...typeof $.author=="string"&&$.author.trim()?{author:$.author.trim()}:{},...We[0]?.created_at&&typeof We[0].created_at=="string"?{at:We[0].created_at}:{},drafts:We.map(ae=>({id:ae.id,title:q(typeof ae.target_page_id=="string"?ae.target_page_id:"")||pi(ae.id)}))}:void 0,vi=R==="changeset"&&ie==="open"?{drafts:Lt,changesetId:$.id}:R==="draft"&&ie==="open"&&!gt&&!$.changeset_id?{drafts:1,draftId:$.id}:void 0,Gs=R==="draft"&&ie==="promoted"&&S?{open:"page",pageId:S}:sd(R,$,r),bi=Z?"applied":R==="run"?$.manual_mode==="plan"?"plan run":"run":R==="event"&&$.approved_plan_run_id?"approval":void 0;return{id:$.id,kind:R,parent:P,children:O,state:ie,tone:Ws(R,ie),title:ge,...bi?{subtitle:bi}:{},meta:ke,...Q?{skill:Q}:{},...S?{pageId:S}:{},...R==="run"?{runId:$.id}:{},...Ye?{needsYou:Ye}:{},emphasis:Xe,...mi?{changeset:mi}:{},...vi?{gate:vi}:{},chips:ie?[{text:ie,tone:Ws(R,ie)}]:[],target:Gs,collapsible:O.length>0}}),k=new Map;for(let $ of x){let R=h($.id),P=k.get(R)??[];P.push($),k.set(R,P)}let y=[...k.keys()].sort(($,R)=>$-R),b=240,_=48,E=22,I=32,C=48,A=$=>$.needsYou?172:$.emphasis==="compact"?64:132,H=[],D=new Map,G=[],W=C+132;for(let $ of y){let R=k.get($)??[],P=I+$*(b+_),O=[...new Set(R.map(S=>S.kind!=="draft"?js[S.kind]:l.get(S.id)?._synthetic_page===!0?"Page":"Draft"))].join(" / ");R.some(S=>!u(S.id))&&G.push({label:O,x:P});let Z=C;R.forEach(S=>{let Q=u(S.id),ge=A(S),ke=Z;Q||(Z+=ge+E);let ie={id:S.id,column:$,x:P,y:ke,width:b,height:ge,hidden:Q};H.push(ie),D.set(S.id,ie),!Q&&ke+ge>W&&(W=ke+ge)})}let X=[];for(let $ of x){if(!$.parent)continue;let R=D.get($.parent),P=D.get($.id);if(!R||!P||P.hidden)continue;let O=R.x+R.width,Z=R.y+R.height/2,S=P.x,Q=P.y+P.height/2,ge=(O+S)/2;X.push({from:R.id,to:P.id,path:`M ${O} ${Z} C ${ge} ${Z}, ${ge} ${Q}, ${S} ${Q}`,style:$.kind==="draft"?"promoted":"solid"})}let re={};for(let $ of x){let R=h($.id),P=k.get(R)??[],O=P.findIndex(S=>S.id===$.id),Z={};$.parent&&(Z.back=$.parent),$.children[0]&&!e.has($.id)&&(Z.next=$.children[0]),O>0&&P[O-1]&&(Z.up=P[O-1].id),O>=0&&O+1<P.length&&P[O+1]&&(Z.down=P[O+1].id),re[$.id]=Z}let se=Math.max(420,I*2+y.length*b+Math.max(0,y.length-1)*_),be=H[0]?.id??r,J={rootEventId:r,nodes:x,columns:G.map($=>$.label),loadingMore:!1},V={nodes:H,wires:X,bounds:{width:se,height:Math.max(240,W+32)},columnHeaders:G,lanes:[{index:0,y:C,height:Math.max(96,W-C)}]};return{view:J,layout:V,focus:{first:be,steps:re}}}var K=class extends L{constructor(){super(...arguments);this.initialRunId="";this.hideHeader=!1;this.pushActive=!1;this.recentRuns=[];this.runFilter="";this.runnerPaused=!1;this.subTab="detail";this.loading=!1;this.discovered=!1;this.runIdInput="";this.runtimes=[];this.skills=[];this.triggerOpen=!1;this.runnerActionPending=!1;this.selectedThreadNodeId="";this.approving=!1;this.loadGeneration=0;this.refreshing=!1;this.pendingPushRefresh=!1;this.collapsed=new Set;this.livePollStartedAt=0;this.lastLiveSignature=""}static{this.styles=[N,B`
      :host {
        display: flex;
        flex-direction: column;
        height: 100%;
        min-height: 0;
        container-type: inline-size;
        background: var(--vscode-editor-background);
        color: var(--vscode-foreground);
        font-family: var(--vscode-font-family);
      }

      header.runs-header {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
        padding: 10px 14px;
        background: var(--vscode-sideBar-background);
        border-bottom: 1px solid var(--escurel-border);
      }

      .title {
        font-weight: 600;
        margin-right: auto;
      }

      nav.recent-runs {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
        padding: 6px 14px;
        background: var(--vscode-sideBar-background);
        border-bottom: 1px solid var(--escurel-border);
      }

      .recent-label {
        font-size: 0.85em;
        color: var(--escurel-muted);
      }

      input.run-input {
        min-width: 240px;
        font-family: var(--vscode-editor-font-family);
        padding: 4px 8px;
        border-radius: 6px;
        border: 1px solid var(--vscode-input-border);
        background: var(--vscode-input-background);
        color: var(--vscode-input-foreground);
      }

      button {
        font: inherit;
        padding: 4px 10px;
        border-radius: 6px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-button-secondaryBackground);
        color: var(--vscode-button-secondaryForeground);
        cursor: pointer;
      }

      button.primary {
        background: var(--vscode-button-background);
        color: var(--vscode-button-foreground);
        border-color: transparent;
      }

      button[aria-pressed='true'] {
        border-color: var(--vscode-focusBorder);
        color: var(--vscode-textLink-foreground);
        font-weight: 600;
      }

      main.runs-body {
        flex: 1;
        min-height: 0;
        overflow: auto;
        padding: 12px 20px;
        display: flex;
        flex-direction: column;
      }

      .runs-detail-measure {
        width: 100%;
        max-width: 980px;
        margin-inline: auto;
        box-sizing: border-box;
        display: flex;
        flex-direction: column;
      }

      .runs-detail-measure escurel-run-detail {
        padding: 12px 0 40px;
      }

      escurel-thread-canvas {
        flex: 1;
        min-height: 360px;
      }

      .error-box {
        padding: 8px 10px;
        border: 1px solid var(--vscode-errorForeground);
        color: var(--vscode-errorForeground);
        border-radius: 6px;
        margin-bottom: 10px;
      }

      .runner-bar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
        padding: 7px 14px;
        background: var(--vscode-editor-background);
        border-bottom: 1px solid var(--escurel-border);
        font-size: 0.88em;
      }

      .runner-bar .spacer {
        margin-right: auto;
      }

      .toolbar-segmented {
        display: inline-flex;
        border: 1px solid var(--escurel-border);
        border-radius: 6px;
        overflow: hidden;
      }

      .toolbar-segmented button {
        border: none;
        border-radius: 0;
        padding: 4px 10px;
        background: transparent;
        color: var(--escurel-muted);
      }

      .toolbar-segmented button + button {
        border-left: 1px solid var(--escurel-border);
      }

      .toolbar-segmented button[aria-pressed='true'] {
        background: var(--vscode-editor-background);
        color: var(--vscode-foreground);
        font-weight: 600;
      }

      .subtab-count {
        margin-left: 5px;
        font-size: 0.85em;
        color: var(--escurel-muted);
        font-variant-numeric: tabular-nums;
      }

      .run-log-strip {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px 12px;
        padding: 9px 12px;
        margin-bottom: 10px;
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        background: var(--vscode-sideBar-background);
        font-size: 0.9em;
      }

      .run-log-strip-info {
        display: flex;
        flex-wrap: wrap;
        align-items: baseline;
        gap: 6px 10px;
        margin-right: auto;
      }

      .run-log-strip-title {
        font-weight: 600;
      }

      .run-log-strip-meta {
        color: var(--escurel-muted);
        font-size: 0.92em;
        font-variant-numeric: tabular-nums;
      }

      .run-log-strip-actions {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
      }

      .log-pane-header {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px 12px;
        padding: 10px 14px;
        margin-bottom: 12px;
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        background: var(--vscode-sideBar-background);
      }

      .log-pane-heading {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
        margin-right: auto;
      }

      .log-pane-heading h2 {
        margin: 0;
        font-size: 1.05em;
        font-weight: 600;
      }

      .log-pane-actions {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
      }

      details.runner-info {
        position: relative;
      }

      details.runner-info > summary {
        list-style: none;
        cursor: pointer;
      }

      details.runner-info > summary::-webkit-details-marker {
        display: none;
      }

      .runner-popover {
        position: absolute;
        top: calc(100% + 6px);
        left: 0;
        z-index: 30;
        min-width: 280px;
        max-width: 360px;
        padding: 10px 12px;
        border-radius: 8px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-editor-background);
        box-shadow: 0 8px 24px rgba(15, 23, 42, 0.14);
        display: flex;
        flex-direction: column;
        gap: 10px;
      }

      .runner-popover-entry {
        display: flex;
        flex-direction: column;
        gap: 4px;
        padding-top: 8px;
        border-top: 1px solid var(--escurel-border);
      }

      .runner-popover-entry:first-child {
        padding-top: 0;
        border-top: none;
      }

      .runner-popover-head {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 6px;
      }

      .runner-popover-name {
        font-weight: 600;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }

      .runner-popover-slots {
        font-size: 0.85em;
        color: var(--escurel-muted);
        font-variant-numeric: tabular-nums;
        white-space: nowrap;
      }

      .runner-popover-defaults {
        font-size: 0.85em;
        color: var(--escurel-muted);
      }

      .runner-popover-harnesses {
        display: flex;
        flex-wrap: wrap;
        gap: 4px;
      }

      .runner-tag {
        display: inline-flex;
        align-items: center;
        padding: 1px 6px;
        border-radius: 999px;
        font-size: 0.78em;
        border: 1px solid var(--escurel-border);
        color: var(--escurel-muted);
        background: var(--vscode-sideBar-background);
      }

      .runner-tag.exclusive {
        color: var(--vscode-charts-orange, var(--vscode-editorWarning-foreground));
        border-color: color-mix(in srgb, currentColor 35%, transparent);
        background: color-mix(in srgb, currentColor 10%, transparent);
        font-weight: 600;
      }

      .run-list-empty {
        padding: 6px 4px;
        font-size: 0.86em;
      }

      .runs-layout {
        flex: 1;
        min-height: 0;
        display: grid;
        grid-template-columns: 270px minmax(0, 1fr);
      }

      .runs-sidebar {
        border-right: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background);
        padding: 10px;
        display: flex;
        flex-direction: column;
        gap: 8px;
        overflow: auto;
        min-width: 0;
      }

      .runs-sidebar .run-input {
        width: 100%;
        min-width: 0;
        box-sizing: border-box;
        font-family: var(--vscode-font-family);
      }

      .run-list {
        display: flex;
        flex-direction: column;
        gap: 4px;
      }

      .run-list-item {
        width: 100%;
        text-align: left;
        display: flex;
        flex-direction: column;
        gap: 2px;
        padding: 7px 9px;
        border-radius: 6px;
        border: 1px solid transparent;
        background: transparent;
      }

      .run-list-item:hover {
        background: var(--vscode-list-hoverBackground, #F1F5F9);
      }

      .run-list-item[aria-pressed='true'] {
        background: var(--vscode-editor-inactiveSelectionBackground, #E2E8F0);
        border-color: var(--escurel-border);
        color: var(--vscode-foreground);
      }

      .run-list-item-top {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 6px;
        width: 100%;
      }

      .run-list-title {
        font-weight: 600;
        font-size: 0.9em;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }

      .run-list-meta {
        font-size: 0.78em;
        color: var(--escurel-muted);
      }

      .lineage-strip {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
        padding: 8px 12px;
        margin-bottom: 10px;
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        background: var(--vscode-sideBar-background);
        font-size: 0.86em;
      }

      .lineage-strip-label {
        font-weight: 600;
        color: var(--escurel-muted);
        margin-right: 4px;
      }

      .lineage-node {
        display: inline-flex;
        align-items: center;
        gap: 5px;
        padding: 2px 8px;
        border-radius: 999px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-editor-background);
        color: inherit;
        font: inherit;
        font-size: 0.94em;
        cursor: pointer;
      }

      .lineage-node:hover {
        border-color: var(--vscode-focusBorder);
      }

      .lineage-node strong {
        font-weight: 600;
      }

      .lineage-node.done,
      .lineage-node.processed,
      .lineage-node.approved,
      .lineage-node.promoted {
        border-color: color-mix(in srgb, var(--vscode-charts-green) 45%, transparent);
      }

      .lineage-node.failed,
      .lineage-node.dead_letter {
        border-color: color-mix(in srgb, var(--vscode-errorForeground) 45%, transparent);
      }

      .thread-pane {
        flex: 1;
        min-height: 0;
        display: flex;
        flex-direction: column;
      }

      .thread-action-bar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
        padding: 8px 12px;
        margin-top: 8px;
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        background: var(--vscode-sideBar-background);
        font-size: 0.88em;
      }

      .thread-action-bar .spacer {
        margin-right: auto;
      }

      .thread-action-kind {
        text-transform: uppercase;
        letter-spacing: 0.05em;
        font-size: 0.78em;
        font-weight: 600;
        color: var(--escurel-muted);
      }

      @container (max-width: 760px) {
        .runs-layout {
          grid-template-columns: 1fr;
        }
        .runs-sidebar {
          border-right: none;
          border-bottom: 1px solid var(--escurel-border);
          max-height: 180px;
        }
      }

      .badge {
        display: inline-flex;
        align-items: center;
        padding: 2px 8px;
        border-radius: 999px;
        font-size: 0.84em;
        font-weight: 600;
        border: 1px solid var(--escurel-border);
      }

      .badge.ok,
      .badge.warn,
      .badge.bad,
      .badge.accent {
        background: color-mix(in srgb, currentColor 12%, transparent);
        border-color: color-mix(in srgb, currentColor 35%, transparent);
      }

      .badge.ok {
        color: var(--vscode-charts-green);
      }
      .badge.warn {
        color: var(--vscode-charts-orange, var(--vscode-editorWarning-foreground));
      }
      .badge.bad {
        color: var(--vscode-errorForeground);
      }
      .badge.accent {
        color: var(--vscode-textLink-foreground);
      }

      .control-banner {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        padding: 8px 10px;
        border-radius: 6px;
        border: 1px solid var(--escurel-border);
        margin-bottom: 10px;
        font-size: 0.9em;
      }

      .control-banner.ok {
        color: var(--vscode-charts-green);
        background: color-mix(in srgb, currentColor 12%, transparent);
        border-color: color-mix(in srgb, currentColor 35%, transparent);
      }

      .control-banner.warn {
        color: var(--vscode-charts-orange, var(--vscode-editorWarning-foreground));
        background: color-mix(in srgb, currentColor 12%, transparent);
        border-color: color-mix(in srgb, currentColor 35%, transparent);
      }

      .control-banner.error {
        color: var(--vscode-errorForeground);
        background: color-mix(in srgb, currentColor 12%, transparent);
        border-color: color-mix(in srgb, currentColor 35%, transparent);
      }

      .link-btn {
        background: none;
        border: none;
        padding: 0;
        color: var(--vscode-textLink-foreground);
        text-decoration: underline;
      }

      .empty-state {
        padding: 28px 16px;
        text-align: center;
        color: var(--escurel-muted);
        border: 1px dashed var(--escurel-border);
        border-radius: 8px;
        margin: 12px 0;
      }

      .muted {
        color: var(--escurel-muted);
      }

      @container (max-width: 720px) {
        header.runs-header {
          padding: 8px 10px;
        }
      }
    `]}disconnectedCallback(){this.stopLivePolling(),super.disconnectedCallback()}stopLivePolling(){this.livePollTimer!==void 0&&(clearInterval(this.livePollTimer),this.livePollTimer=void 0),this.livePollStartedAt=0}shouldPollLive(){let e=this.lineage?.nodes??[];return this.runView?.status==="running"||e.some(n=>n.type==="run"&&n.state==="running")?!0:!!(this.approvedPlanInfo&&(!this.approvedPlanInfo.executingRunId||e.some(n=>n.id===this.approvedPlanInfo?.executingRunId&&n.state==="running")))}ensureLivePolling(e){if(!e||this.pushActive){this.stopLivePolling();return}this.livePollTimer===void 0&&(this.livePollStartedAt=Date.now(),this.livePollTimer=setInterval(()=>{if(this.pushActive||Date.now()-this.livePollStartedAt>12e4){this.stopLivePolling();return}this.refreshLive()},2500))}async fetchFullLineage(e){if(!this.transport?.listLineage)return{root_event_id:e,nodes:[]};let t=new Map,n;for(let s=0;s<20;s+=1){let a=await this.transport.listLineage({root_event_id:e,...n?{cursor:n}:{}}).catch(()=>null);if(!a)break;for(let l of a.nodes??[]){let d=t.get(l.id);if(!d)t.set(l.id,{...l});else{let p=Object.fromEntries(Object.entries(l).filter(([,h])=>h!=null));t.set(l.id,{...d,...p})}}if(!a.next_cursor||a.next_cursor===n)break;n=a.next_cursor}return{root_event_id:e,nodes:[...t.values()]}}emitCountsChangedIfSettled(e){let t=e.map(n=>`${n.id}:${n.state??""}`).sort().join("|");this.lastLiveSignature&&t!==this.lastLiveSignature&&this.dispatchEvent(new CustomEvent("escurel-counts-changed",{detail:{},bubbles:!0,composed:!0})),this.lastLiveSignature=t}willUpdate(e){e.has("initialRunId")&&this.initialRunId&&this.runIdInput!==this.initialRunId&&(this.runIdInput=this.initialRunId)}updated(e){e.has("pushActive")&&(this.pushActive?this.stopLivePolling():this.ensureLivePolling(this.shouldPollLive())),this.transport&&(e.has("transport")||e.has("initialRunId"))&&(this.initialRunId?queueMicrotask(()=>void this.loadRun(this.initialRunId)):e.has("transport")&&queueMicrotask(()=>void this.discoverRuns()))}notifyPushEvent(e){if(this.transport){if(this.loading||this.refreshing){this.pendingPushRefresh=!0;return}this.refreshLive()}}reportError(e){this.error=e}async fetchRecentEvents(){let e={events:[],has_more:!1},t=this.transport?.listEvents?await this.transport.listEvents({label_skill:"escurel:run",newest_first:!0,limit:25}).catch(()=>e):e;return t.events?.length||!this.transport?.listInbox?t.events??[]:(await this.transport.listInbox({limit:25}).catch(()=>e)).events??[]}async refreshLive(){if(!this.transport||this.loading||this.refreshing)return;let e=this.runView?.runId;if(!e){this.recentRuns.length===0&&!this.runIdInput.trim()&&await this.discoverRuns();return}this.refreshing=!0;try{let t=await this.fetchRecentEvents();t.length&&(this.recentRuns=Ge(t)),await this.loadRun(e,{inPlace:!0})}finally{this.refreshing=!1,this.pendingPushRefresh&&(this.pendingPushRefresh=!1,queueMicrotask(()=>void this.refreshLive()))}}async discoverRuns(){if(this.transport){this.loading=!0,this.error=void 0;try{let[e,t]=await Promise.all([this.transport.listRuntimes?this.transport.listRuntimes().catch(()=>({runtimes:[]})):Promise.resolve({runtimes:[]}),this.transport.listSkills().catch(()=>[])]);this.runtimes=e.runtimes??[],this.skills=t,this.recentRuns=Ge(await this.fetchRecentEvents()),this.discovered=!0;let n=this.recentRuns[0]?.runId;n?(this.runIdInput=n,await this.loadRun(n)):(this.runView=void 0,this.threadView=void 0,this.threadLayout=void 0,this.threadFocus=void 0,this.transcript=void 0,this.cachedTranscript=void 0)}catch(e){this.error=e instanceof Error?e.message:String(e),this.discovered=!0}finally{this.loading=!1,this.pendingPushRefresh&&!this.refreshing&&(this.pendingPushRefresh=!1,queueMicrotask(()=>void this.refreshLive()))}}}async fetchTranscriptState(e,t){if(!this.transport?.fetchRunTranscript)return{status:"absent",message:"Transcripts are not exposed by this server."};let n=t?.trim().toLowerCase()==="running";try{let s=await this.transport.fetchRunTranscript(e);if(s?.blob?.bytes_base64){let a=ns(s.blob.bytes_base64);return{status:"ready",records:as(a),raw:a,...typeof s.blob.size=="number"?{bytes:s.blob.size}:{}}}return n?{status:"pending",message:"The transcript is stored when the run finishes."}:{status:"absent",message:"No transcript stored for this run."}}catch(s){let a=oe(s),l=(s instanceof Ke?s.code:void 0)??a;return l.includes("transcript_absent")?n?{status:"pending",message:"The transcript is stored when the run finishes."}:{status:"absent",message:"No transcript stored for this run."}:l.includes("transcript_expired")?{status:"expired",message:"This run transcript is past its retention window."}:l.includes("run_not_found")?n?{status:"pending",message:"The transcript is stored when the run finishes."}:{status:"not-found",message:"Transcript unavailable for this run."}:{status:"error",message:a}}}async retryTranscript(){let e=this.runView?.runId||this.runIdInput.trim();if(!e)return;let t=this.loadGeneration;this.cachedTranscript=void 0,this.transcript={status:"loading"};let n=await this.fetchTranscriptState(e,this.runView?.status);t===this.loadGeneration&&(this.cachedTranscript=n,this.transcript=n)}async loadRun(e,t={}){let n=e.trim();if(!this.transport||!n)return;let s=t.inPlace===!0,a=s?this.loadGeneration:++this.loadGeneration;s||(this.loading=!0,this.error=void 0,this.runIdInput=n,this.cachedTranscript=void 0,this.runView=void 0,this.threadView=void 0,this.threadLayout=void 0,this.threadFocus=void 0,this.transcript=void 0,this.rootEventId=void 0,this.runPageId=void 0,this.lineage=void 0,this.collapsed=new Set,this.steerReplyState=void 0,this.selectedThreadNodeId="",this.approvedPlanInfo=void 0);try{let[l,d]=await Promise.all([this.transport.listEvents?.({run_id:n})??Promise.resolve({events:[],has_more:!1}),this.transport.listRuntimes?this.transport.listRuntimes().catch(()=>({runtimes:this.runtimes})):Promise.resolve({runtimes:this.runtimes})]);if(a!==this.loadGeneration)return;this.runtimes=d.runtimes??this.runtimes;let p=l.events.find(A=>A.root_event_id)?.root_event_id??l.events[0]?.event_id;this.rootEventId=p;let h=l.events.find(A=>A.title==="run-started")??l.events[0];this.runPageId=h?.instance_page_id??l.events.find(A=>A.instance_page_id)?.instance_page_id??void 0;let u=p?await this.fetchFullLineage(p):{root_event_id:n,nodes:[]};if(a!==this.loadGeneration)return;let f=this.transport.getRunToolCalls?await this.transport.getRunToolCalls({run_id:n,limit:100}).catch(()=>({run_id:n,calls:[],next_after:null})):{run_id:n,calls:[],next_after:null};if(a!==this.loadGeneration)return;let m=nd(n,l.events,u.nodes??[],this.runtimes),x=s?this.runView:void 0,k=Ur(x?{...m,calls:x.calls,nextAfter:x.nextAfter}:m,f);this.runView=k;let y=u.nodes??[];this.approvedPlanInfo=hi(y).get(n),this.lineage=p&&y.length?{rootEventId:p,nodes:y}:void 0,this.layoutThread(),this.emitCountsChangedIfSettled(y),k.status==="running"||y.some(A=>A.type==="run"&&A.state==="running")?this.ensureLivePolling(!0):this.approvedPlanInfo&&(!this.approvedPlanInfo.executingRunId||y.some(A=>A.id===this.approvedPlanInfo?.executingRunId&&A.state==="running"))?this.ensureLivePolling(!0):s&&this.ensureLivePolling(!1);let _=jr(l.events,n),E=_!=="Run"?_:k.skill??_,I=this.approvedPlanInfo&&k.status.trim().toLowerCase()==="planned"?"approved":Ie(k.status);if(this.recentRuns=this.recentRuns.map(A=>A.runId===n?{...A,title:E,status:I}:A),s&&this.cachedTranscript?.status==="ready"&&k.status!=="running")return;let C=await this.fetchTranscriptState(n,k.status);if(a!==this.loadGeneration)return;this.cachedTranscript=C,this.transcript=C,this.discovered=!0}catch(l){if(a!==this.loadGeneration||s)return;this.error=oe(l)}finally{a===this.loadGeneration&&(this.loading=!1,!s&&this.pendingPushRefresh&&!this.refreshing&&(this.pendingPushRefresh=!1,queueMicrotask(()=>void this.refreshLive())))}}layoutThread(){let e=this.lineage?ad(this.lineage.rootEventId,this.lineage.nodes,this.collapsed):void 0;this.threadView=e?.view,this.threadLayout=e?.layout,this.threadFocus=e?.focus}askHost(e,t,n){this.dispatchEvent(new CustomEvent(e,{detail:t,bubbles:!0,composed:!0,cancelable:!0}))&&(this.controlBanner={tone:"warn",text:`This view cannot open it here. ${n}`})}openPage(e){e&&this.askHost("escurel-open-page",{pageId:e},`Page: ${e}`)}openDraft(e){this.askHost("escurel-review-draft",{draftId:e},`Draft: ${e}`)}viewSkill(e){e&&this.askHost("escurel-view-skill",{skill:e},`Skill: ${e}`)}openRunnerLog(e){let t=(e??this.runView?.runId??this.runIdInput).trim();t&&this.askHost("escurel-open-runner-log",{runId:t},`Local runner.log for run ${t}`)}async loadMoreCalls(e){let t=this.runView;if(!t||!this.transport?.getRunToolCalls)return;let n=this.loadGeneration;try{let s=await this.transport.getRunToolCalls({run_id:t.runId,limit:100,after:e});n===this.loadGeneration&&this.runView&&(this.runView=Ur(this.runView,s))}catch(s){if(n!==this.loadGeneration||!this.runView)return;this.controlBanner={tone:"error",text:`Could not load more steps: ${oe(s)}`},this.runView={...this.runView}}}async handleThreadMessage(e){let t="nodeId"in e?this.threadView?.nodes.find(n=>n.id===e.nodeId):void 0;switch(e.type){case"toggle-collapse":this.collapsed.delete(e.nodeId)||this.collapsed.add(e.nodeId),this.layoutThread();return;case"expand-all":this.collapsed.clear(),this.layoutThread();return;case"open-node":if(!t)return;t.target.open==="run"?await this.showRun(t.target.runId):t.target.open==="page"&&t.target.pageId?this.openPage(t.target.pageId):t.target.open==="review"&&t.target.draftId?this.openDraft(t.target.draftId):this.openPage(t.pageId);return;case"select-node":this.selectedThreadNodeId=e.nodeId;return;case"open-link":e.link==="skill"?this.viewSkill(t?.skill):e.link==="page"?this.openPage(t?.pageId):e.link==="run"&&t?.runId?await this.showRun(t.runId):e.link==="review"&&t?.kind==="draft"&&this.openDraft(t.id);return;case"view-skill":this.viewSkill(e.skill);return;case"open-wikilink":this.askHost("escurel-wikilink",{wikilink:e.wikilink},`Link: ${e.wikilink}`);return;case"start-skill":this.triggerOpen=!0;return;case"promote":case"discard":e.draftId&&this.openDraft(e.draftId);return;case"run-control":e.runId&&await this.handleRunMessage({type:"run-control",action:e.action,runId:e.runId});return;case"refresh":await this.refreshLive();return;case"ready":return;default:}}async showRun(e){this.subTab="detail",this.runView?.runId!==e&&await this.loadRun(e)}async dispatchControl(e){return this.transport?this.transport.sendRunControl?this.transport.sendRunControl(e):Yt(this.transport,e):{kind:"refused",message:"No transport connected."}}async runTenantControl(e){if(!this.runnerActionPending){this.runnerActionPending=!0,this.controlBanner=void 0;try{let t=await this.dispatchControl({action:e});t.kind==="refused"?this.controlBanner={tone:"error",text:t.message}:t.kind==="result"?(this.runnerPaused=e==="pause",this.controlBanner={tone:"ok",text:yt(t.result)}):t.kind==="timeout"&&(this.runnerPaused=e==="pause",this.controlBanner={tone:"warn",text:t.lookupFailed?"Control sent, but the answer could not be read.":"Control sent. Waiting for runner to act."})}finally{this.runnerActionPending=!1}}}async handleRunMessage(e){if(!(!e||typeof e!="object"))switch(e.type){case"load-transcript":{if(this.cachedTranscript?.status==="ready")this.transcript={...this.cachedTranscript};else if(this.runIdInput.trim()){let t=await this.fetchTranscriptState(this.runIdInput.trim(),this.runView?.status);this.cachedTranscript=t,this.transcript=t}else this.transcript={status:"absent",message:"No run selected."};return}case"open-thread":this.subTab="thread";return;case"open-page":this.openPage(e.pageId);return;case"open-produced":this.openPage(this.runView?.producedPageId);return;case"open-output":{let t=this.runView?.calls.find(n=>n.seq===e.seq)?.output;t?.draftId?this.openDraft(t.draftId):this.openPage(t?.branch?t.basePageId:t?.pageId);return}case"view-skill":this.viewSkill(e.skill);return;case"propose-skill-improvement":{let t=this.runView?.skill;t&&this.askHost("escurel-propose-skill-improvement",{skill:t,runId:this.runView.runId},`Skill: ${t}`);return}case"load-more-calls":await this.loadMoreCalls(e.after);return;case"ready":return;case"refresh":this.runIdInput.trim()?await this.loadRun(this.runIdInput.trim()):await this.discoverRuns();return;case"copy-run-id":this.runIdInput&&await navigator.clipboard?.writeText(this.runIdInput).catch(()=>{});return;case"copy-trace-id":await navigator.clipboard?.writeText(e.traceId).catch(()=>{});return;case"steer":{let t=this.runView?.runId??this.runIdInput.trim();if(!t)return;let n=await this.dispatchControl({action:"inject",runId:t,text:e.text}),s=sn(n);this.steerReplyState=s,this.controlBanner={tone:s.sent?"ok":"error",text:s.message};return}case"run-control":{let t=e.runId||this.runView?.runId||this.runIdInput.trim();if(e.action==="approve"){if(this.approving)return;if(!this.transport?.captureEvent){this.controlBanner={tone:"error",text:"This transport does not support approving plans."};return}let a=this.runView?.skill;if(!a||a.startsWith("escurel:")){this.controlBanner={tone:"error",text:"Cannot approve plan: skill name is unavailable for this run."};return}if(!t){this.controlBanner={tone:"error",text:"Cannot approve plan: run id is unavailable."};return}this.approving=!0;try{let l=this.lineage?.nodes.find(G=>G.id===this.rootEventId),d=this.lineage?.nodes.find(G=>G.id===t),p=(typeof d?.parent=="string"&&d.parent.trim()?d.parent.trim():void 0)??this.rootEventId,h=typeof l?.title=="string"&&l.title.trim()?l.title.trim():"",u="",f,m,x,k,y,b,_;if(p&&this.transport.listEvents){let W=(await this.transport.listEvents({event_id:p}).catch(()=>({events:[],has_more:!1}))).events[0];if(W){W.title?.trim()&&(h=W.title.trim()),W.body?.trim()&&(u=W.body.trim()),W.instance_page_id?.trim()&&(f=W.instance_page_id.trim());let X=W.provenance?.manual&&typeof W.provenance.manual=="object"?W.provenance.manual:void 0,re=W.provenance?.requires&&typeof W.provenance.requires=="object"?W.provenance.requires:void 0,se=J=>typeof J=="string"&&J.trim()?J.trim():void 0;m=se(X?.harness),x=se(X?.model);let be=se(X?.thinking)?.toLowerCase();if((be==="low"||be==="medium"||be==="high"||be==="max")&&(k=be),b=se(re?.harness),Array.isArray(re?.labels)){let J=re.labels.map(V=>se(V)).filter(V=>!!V);J.length>0&&(_=J)}_?.some(J=>J.startsWith("runner:"))||(y=se(X?.runner_id)??se(X?.runner))}}let E=this.runView?.targetPageId||this.runPageId||f||(typeof l?.instance_page_id=="string"?l.instance_page_id:void 0),I=h?h.startsWith("Approve:")?h:`Approve: ${h}`:void 0,C=m||b||this.runView?.harness,A=on({skill:a,...E?{pageId:E}:{},planRunId:t,...C?{harness:C}:{},...x?{model:x}:{},...k?{thinking:k}:{},...y?{runnerId:y}:{},..._?{requiresLabels:_}:{},...b?{requiresHarness:b}:{},...I?{title:I}:{},...u?{body:u}:{}}),H=await this.transport.captureEvent(A);this.controlBanner={tone:"ok",text:`Plan approved; queued event ${H.event_id}.`,...H.run_id?{newRunId:H.run_id}:{}};let D=await this.fetchRecentEvents();D.length&&(this.recentRuns=Ge(D)),this.runIdInput.trim()&&await this.loadRun(this.runIdInput.trim(),{inPlace:!0}),this.ensureLivePolling(!0),this.dispatchEvent(new CustomEvent("escurel-run-triggered",{bubbles:!0,composed:!0,detail:{source:"runs-approve",eventId:H.event_id,runId:H.run_id}})),this.dispatchEvent(new CustomEvent("escurel-counts-changed",{detail:{},bubbles:!0,composed:!0}))}catch(l){this.controlBanner={tone:"error",text:l instanceof Error?l.message:String(l)}}finally{this.approving=!1}return}let n;if(e.action==="cancel"&&t)n={action:"cancel",runId:t};else if(e.action==="retry"&&t)n={action:"retry",runId:t};else if(e.action==="requeue"){let a=this.rootEventId;if(!a){this.controlBanner={tone:"error",text:"Cannot requeue: root event ID is unavailable for this run."};return}n={action:"requeue",eventId:a}}if(!n)return;let s=await this.dispatchControl(n);s.kind==="refused"?this.controlBanner={tone:"error",text:s.message}:s.kind==="result"?(this.controlBanner={tone:s.result.outcome==="refused"?"error":"ok",text:yt(s.result),...s.result.newRunId?{newRunId:s.result.newRunId}:{}},s.result.outcome!=="refused"&&(n.action==="retry"||n.action==="requeue")&&this.dispatchEvent(new CustomEvent("escurel-run-triggered",{bubbles:!0,composed:!0,detail:{source:`runs-${n.action}`,runId:s.result.newRunId}})),this.runIdInput.trim()&&await this.loadRun(this.runIdInput.trim())):s.kind==="timeout"&&(this.controlBanner={tone:"warn",text:s.lookupFailed?"Request sent, but the answer could not be read.":"Request sent. The runner acts on it as it polls."});return}default:}}renderThreadSelectionBar(){let e=this.threadView?.nodes.find(n=>n.id===this.selectedThreadNodeId);if(!e)return c;let t=e.chips[0]?At(e.chips[0].text).text:"";return o`<div class="thread-action-bar" role="region" aria-label="Selected node actions">
      <span class="thread-action-kind">${e.subtitle||e.kind}</span>
      <strong>${e.title}</strong>
      ${t?o`<span class="badge">${t}</span>`:c}
      <span class="spacer"></span>
      ${e.target.open==="run"?o`<button
            type="button"
            class="primary"
            @click=${()=>void this.showRun(e.target.open==="run"?e.target.runId:e.id)}
          >
            Open Run
          </button>`:c}
      ${e.pageId?o`<button
            type="button"
            class=${e.target.open==="page"?"primary":""}
            @click=${()=>this.openPage(e.pageId)}
          >
            Open Document
          </button>`:c}
      ${e.target.open==="review"&&e.target.draftId?o`<button
            type="button"
            class="primary"
            @click=${()=>e.target.open==="review"&&e.target.draftId?this.openDraft(e.target.draftId):void 0}
          >
            Review Draft
          </button>`:c}
      ${e.needsYou?.reason==="approve-plan"?o`<button
            type="button"
            class="primary"
            @click=${()=>void this.handleRunMessage({type:"run-control",action:"approve",runId:e.id})}
          >
            Approve Plan
          </button>`:c}
      ${e.skill?o`<button type="button" @click=${()=>this.viewSkill(e.skill)}>View Skill</button>`:c}
    </div>`}transcriptMetaSummary(){let e=this.transcript?.status==="ready"?this.transcript:void 0,t=this.runView?.transcript,n=e?e.records.length:t?.records,s=e?.bytes??t?.bytes;if(n!==void 0&&n>0){let a=[`${n} ${n===1?"record":"records"}`];return s!==void 0&&s>0&&a.push(ss(s)),{count:n,text:a.join(" \xB7 ")}}return!this.transcript||this.transcript.status==="loading"?{text:"Loading transcript\u2026"}:this.transcript.status==="pending"?{text:"Stored when run finishes"}:this.transcript.status==="ready"?{count:0,text:"0 records"}:{text:"No stored transcript"}}renderRunLogStrip(){let e=this.runView;if(!e)return c;let t=this.transcriptMetaSummary();return o`<div class="run-log-strip" role="region" aria-label="Run log and transcript">
      <div class="run-log-strip-info">
        <span class="run-log-strip-title">Log &amp; Transcript</span>
        <span class="run-log-strip-meta">${t.text}</span>
      </div>
      <div class="run-log-strip-actions">
        <button
          type="button"
          data-action="open-transcript"
          @click=${()=>{this.subTab="log"}}
        >
          View Log &amp; Transcript
        </button>
        <button
          type="button"
          data-action="open-runner-log"
          @click=${()=>this.openRunnerLog(e.runId)}
        >
          Open local runner.log
        </button>
      </div>
    </div>`}renderLogPane(){let e=this.runView;if(!e)return c;let t=this.transcriptMetaSummary(),n=e.status==="failed"||e.status==="dead_letter"?"bad":e.status==="processed"||e.status==="planned"?"ok":"accent";return o`<div class="runs-detail-measure">
      <div class="log-pane-header">
        <div class="log-pane-heading">
          <h2>${mr(e).title}</h2>
          <span class=${`badge ${n}`}>${Ie(e.status)}</span>
          <span class="run-log-strip-meta">${t.text}</span>
        </div>
        <div class="log-pane-actions">
          <button
            type="button"
            data-action="refresh-transcript"
            @click=${()=>void this.retryTranscript()}
          >
            Refresh
          </button>
          <button
            type="button"
            data-action="open-runner-log"
            @click=${()=>this.openRunnerLog(e.runId)}
          >
            Open local runner.log
          </button>
        </div>
      </div>
      <escurel-run-transcript
        .state=${this.transcript}
        .runId=${e.runId}
        .showLocalLogAction=${!0}
        @escurel-transcript-retry=${()=>void this.retryTranscript()}
        @escurel-open-runner-log=${s=>{s.stopPropagation(),this.openRunnerLog(s.detail?.runId??e.runId)}}
      ></escurel-run-transcript>
    </div>`}renderInlineLineageStrip(){let e=this.threadView?.nodes??[];if(!e.length)return c;let t=e.length>5,n=t?[e[0],...e.filter(s=>s.id===this.runView?.runId&&s.id!==e[0].id&&s.id!==e.at(-1).id),e.at(-1)]:e;return o`<div class="lineage-strip" aria-label="Lineage">
      <span class="lineage-strip-label">Lineage:</span>
      ${n.map((s,a)=>o`
          ${a>0?o`<span class="muted" aria-hidden="true">→</span>`:c}
          <button
            type="button"
            class=${`lineage-node ${s.state??""}`}
            @click=${()=>void this.handleThreadMessage({type:"open-node",nodeId:s.id})}
          >
            <strong>${s.title}</strong>
            ${s.chips[0]?o`<span class="muted">${At(s.chips[0].text).text}</span>`:c}
          </button>
        `)}
      ${t?o`<button
            type="button"
            class="link-btn"
            @click=${()=>{this.subTab="thread"}}
          >
            View full graph (${e.length} nodes) →
          </button>`:c}
    </div>`}render(){let e=!this.loading&&!this.runView&&this.discovered,t=!!(this.threadView&&this.threadLayout&&this.threadFocus),n=ot(this.runtimes),s=n.onlineCount>0,a=this.runFilter.trim().toLowerCase(),l=a?this.recentRuns.filter(h=>h.title.toLowerCase().includes(a)||h.runId.toLowerCase().includes(a)||h.status.toLowerCase().includes(a)):this.recentRuns,d=this.loading||this.runnerActionPending||this.approving,p=this.approving?"Approving plan\u2026":this.runnerActionPending?this.runnerPaused?"Resuming runner\u2026":"Pausing runner\u2026":`Loading run ${this.runIdInput||""}\u2026`.trim();return o`
      ${d?o`<div class="escurel-progress-bar" role="progressbar" aria-label=${p}></div>`:c}
      ${this.hideHeader?c:o`<header class="runs-header">
            <span class="title">Runs &amp; Harnesses</span>
            <button
              type="button"
              @click=${()=>void(this.runIdInput.trim()?this.loadRun(this.runIdInput):this.discoverRuns())}
            >
              Refresh
            </button>
          </header>`}
      <section class="runner-bar" aria-label="Runner toolbar">
        <details class="runner-info">
          <summary class=${`badge ${s?"ok":"warn"}`}>
            ${s?`${n.onlineCount} runner${n.onlineCount===1?"":"s"} online (${n.liveRuns}/${n.maxConcurrent||"\u221E"}) \u25BE`:"No runner online \u25BE"}
          </summary>
          <div class="runner-popover">
            ${n.onlineRunners.length?n.onlineRunners.map(h=>{let u=bt(h),f=h.default_harness??h.harnesses.find(b=>b.available!==!1)?.name,m=f?h.harnesses.find(b=>b.name===f)?.default_model:void 0,x=[f,m,h.default_thinking].map(b=>b?.trim()).filter(Boolean).join(" \xB7 "),k=Vi(h.labels),y=(h.harnesses??[]).filter(b=>b.available!==!1);return o`<div class="runner-popover-entry">
                    <div class="runner-popover-head">
                      <span class="runner-popover-name" title=${h.runner_id}>${u}</span>
                      <span class="runner-popover-slots"
                        >${h.live_runs}/${h.max_concurrent||"\u221E"}</span
                      >
                    </div>
                    ${x?o`<div class="runner-popover-defaults">${x}</div>`:c}
                    <div class="runner-popover-harnesses">
                      ${h.exclusive?o`<span class="runner-tag exclusive">exclusive</span>`:c}
                      ${y.map(b=>o`<span class="badge accent">${b.name}</span>`)}
                      ${k.map(b=>o`<span class="runner-tag">${b}</span>`)}
                    </div>
                  </div>`}):o`<span class="muted">No active local or external runner connected.</span>`}
          </div>
        </details>
        ${s?o`<button
              type="button"
              data-action=${this.runnerPaused?"resume-runner":"pause-runner"}
              ?disabled=${this.runnerActionPending}
              @click=${()=>void this.runTenantControl(this.runnerPaused?"resume":"pause")}
            >
              ${this.runnerActionPending?o`<span class="escurel-spinner" aria-hidden="true"></span>${this.runnerPaused?"Resuming\u2026":"Pausing\u2026"}`:this.runnerPaused?"Resume Runner":"Pause Runner"}
            </button>`:o`<button
              type="button"
              data-action="start-runner"
              @click=${()=>this.dispatchEvent(new CustomEvent("escurel-start-runner",{bubbles:!0,composed:!0}))}
            >
              Start Local Runner
            </button>`}
        <span class="spacer"></span>
        <div class="toolbar-segmented" role="group" aria-label="Run view mode">
          <button
            type="button"
            data-subtab="detail"
            aria-pressed=${this.subTab==="detail"?"true":"false"}
            @click=${()=>{this.subTab="detail"}}
          >
            Detail
          </button>
          <button
            type="button"
            data-subtab="log"
            aria-pressed=${this.subTab==="log"?"true":"false"}
            @click=${()=>{this.subTab="log";let h=this.runIdInput.trim();h&&h!==this.runView?.runId&&!this.loading&&this.loadRun(h)}}
          >
            Log &amp; Transcript${(()=>{let h=this.transcriptMetaSummary().count;return h&&h>0?o`<span class="subtab-count">${h}</span>`:c})()}
          </button>
          <button
            type="button"
            data-subtab="thread"
            aria-pressed=${this.subTab==="thread"?"true":"false"}
            @click=${()=>{this.subTab="thread";let h=this.runIdInput.trim();h&&h!==this.runView?.runId&&!this.loading&&this.loadRun(h)}}
          >
            Thread Graph
          </button>
        </div>
        <button
          type="button"
          class="primary"
          data-action="trigger-run"
          @click=${()=>{this.triggerOpen=!0}}
        >
          + Run Skill
        </button>
      </section>
      <div class="runs-layout">
        <aside class="runs-sidebar" aria-label="Runs list">
          <input
            class="run-input"
            aria-label="Filter runs or paste Run ID"
            placeholder="Filter runs or paste ID…"
            .value=${this.runFilter}
            @input=${h=>{this.runFilter=h.target.value}}
            @keydown=${h=>{h.key==="Enter"&&this.runFilter.trim()&&this.loadRun(this.runFilter.trim())}}
          />
          <div class="run-list">
            ${l.map(h=>o`<button
                type="button"
                class="run-list-item"
                data-run-id=${h.runId}
                title=${h.runId}
                aria-pressed=${this.runIdInput===h.runId?"true":"false"}
                @click=${()=>void this.loadRun(h.runId)}
              >
                <span class="run-list-item-top">
                  <span class="run-list-title">${h.title}</span>
                  <span class="badge">${h.status}</span>
                </span>
                <span class="run-list-meta" title=${h.at?de(h.at):h.runId}>${h.at?Pe(h.at):h.shortId}</span>
              </button>`)}
            ${!l.length&&!this.loading?o`<span class="muted run-list-empty">
                  ${this.runFilter.trim()?"Press Enter to load this Run ID.":"No runs recorded yet."}
                </span>`:c}
          </div>
        </aside>
        <main class="runs-body">
          ${this.controlBanner||this.error||this.loading?o`<div class="runs-detail-measure">
                ${this.controlBanner?o`<div class=${`control-banner ${this.controlBanner.tone}`} role="status">
                      <span>${this.controlBanner.text}</span>
                      ${this.controlBanner.newRunId?o`<button
                            type="button"
                            class="link-btn"
                            @click=${()=>void this.loadRun(this.controlBanner.newRunId)}
                          >
                            Open ${this.controlBanner.newRunId} →
                          </button>`:c}
                      <button
                        type="button"
                        class="link-btn"
                        aria-label="Dismiss message"
                        @click=${()=>{this.controlBanner=void 0}}
                      >
                        ×
                      </button>
                    </div>`:c}
                ${this.error?o`<div class="error-box">${this.error}</div>`:c}
                ${this.loading?o`<div class="muted">Loading run ${this.runIdInput}…</div>`:c}
              </div>`:c}
          ${e?o`<div class="runs-detail-measure">
                <div class="empty-state" role="status">
                  No runs recorded yet. Click + Run Skill or paste a Run ID on the left.
                </div>
              </div>`:this.subTab==="detail"?this.runView?o`<div class="runs-detail-measure">
                    ${this.approvedPlanInfo&&this.runView.status.trim().toLowerCase()==="planned"?o`<div class="control-banner ok" role="status">
                          <span>This plan was approved.</span>
                          ${this.approvedPlanInfo.executingRunId?o`<button
                                type="button"
                                class="link-btn"
                                @click=${()=>void this.showRun(this.approvedPlanInfo.executingRunId)}
                              >
                                Open executing run →
                              </button>`:o`<button
                                type="button"
                                class="link-btn"
                                @click=${()=>{this.subTab="thread"}}
                              >
                                View thread graph →
                              </button>`}
                        </div>`:c}
                    ${this.renderInlineLineageStrip()}
                    ${this.renderRunLogStrip()}
                    <escurel-run-detail
                      .view=${this.runView}
                      .transcript=${this.transcript}
                      .steerReply=${this.steerReplyState}
                      .showLocalLogAction=${!0}
                      @escurel-message=${h=>void this.handleRunMessage(h.detail)}
                      @escurel-open-runner-log=${h=>{h.stopPropagation(),this.openRunnerLog(h.detail?.runId??this.runView?.runId)}}
                    ></escurel-run-detail>
                  </div>`:c:this.subTab==="log"?this.runView?this.renderLogPane():c:t?o`<div class="thread-pane">
                    <escurel-thread-canvas
                      .view=${this.threadView}
                      .layout=${this.threadLayout}
                      .focus=${this.threadFocus}
                      @escurel-message=${h=>void this.handleThreadMessage(h.detail)}
                    ></escurel-thread-canvas>
                    ${this.renderThreadSelectionBar()}
                  </div>`:o`<div class="runs-detail-measure">
                    <div class="empty-state" role="status">
                      No lineage graph available for this run yet.
                    </div>
                  </div>`}
        </main>
      </div>
      <escurel-trigger-dialog
        .open=${this.triggerOpen}
        .transport=${this.transport}
        .skill=${this.runView?.skill??this.skills[0]?.id??""}
        .skills=${this.skills}
        .runtimes=${this.runtimes}
        @escurel-close=${()=>{this.triggerOpen=!1}}
        @escurel-triggered=${h=>{this.controlBanner={tone:"ok",text:`Queued event ${h.detail.eventId}.`,...h.detail.runId?{newRunId:h.detail.runId}:{}},this.dispatchEvent(new CustomEvent("escurel-run-triggered",{bubbles:!0,composed:!0,detail:{source:"runs-dialog",eventId:h.detail.eventId,runId:h.detail.runId}}))}}
      ></escurel-trigger-dialog>
    `}};g([w({attribute:!1})],K.prototype,"transport",2),g([w({type:String})],K.prototype,"initialRunId",2),g([w({type:Boolean})],K.prototype,"hideHeader",2),g([w({type:Boolean})],K.prototype,"pushActive",2),g([v()],K.prototype,"recentRuns",2),g([v()],K.prototype,"runFilter",2),g([v()],K.prototype,"runnerPaused",2),g([v()],K.prototype,"runView",2),g([v()],K.prototype,"transcript",2),g([v()],K.prototype,"threadView",2),g([v()],K.prototype,"threadLayout",2),g([v()],K.prototype,"threadFocus",2),g([v()],K.prototype,"subTab",2),g([v()],K.prototype,"loading",2),g([v()],K.prototype,"discovered",2),g([v()],K.prototype,"error",2),g([v()],K.prototype,"runIdInput",2),g([v()],K.prototype,"rootEventId",2),g([v()],K.prototype,"runPageId",2),g([v()],K.prototype,"runtimes",2),g([v()],K.prototype,"skills",2),g([v()],K.prototype,"controlBanner",2),g([v()],K.prototype,"steerReplyState",2),g([v()],K.prototype,"triggerOpen",2),g([v()],K.prototype,"runnerActionPending",2),g([v()],K.prototype,"selectedThreadNodeId",2),g([v()],K.prototype,"approving",2),g([v()],K.prototype,"approvedPlanInfo",2);customElements.get("escurel-runs-panel")||customElements.define("escurel-runs-panel",K);function ld(r){return r.map((i,e)=>{let t=i.metadata??{},n=typeof t.run_id=="string"?t.run_id:void 0;return i.role==="assistant"?{kind:"assistant",key:i.msg_id??`row-${e}`,text:i.content,ts:i.ts,status:"ok",...n?{runId:n}:{},drafts:[]}:{kind:"user",key:i.msg_id??`row-${e}`,text:i.content,ts:i.ts}})}var Fe=class extends L{constructor(){super(...arguments);this.channel="#supply-chain";this.channels=["#supply-chain","#ops","#general"];this.messages=[];this.sending=!1;this.newChatCounter=1}static{this.styles=[N,B`
      :host {
        display: flex;
        flex-direction: column;
        height: 100%;
        min-height: 0;
        container-type: inline-size;
        background: var(--vscode-editor-background);
        color: var(--vscode-foreground);
        font-family: var(--vscode-font-family);
      }

      .error-box {
        margin: 8px 12px 0;
        padding: 6px 10px;
        border: 1px solid var(--vscode-errorForeground);
        color: var(--vscode-errorForeground);
        border-radius: 6px;
      }

      .chat-host {
        flex: 1;
        min-height: 0;
        display: flex;
        flex-direction: column;
      }

      escurel-chat {
        flex: 1;
        height: 100%;
        min-height: 0;
      }

      @container (max-width: 680px) {
        .error-box {
          margin: 6px 8px 0;
        }
      }
    `]}updated(e){(e.has("transport")||e.has("channel"))&&this.transport&&queueMicrotask(()=>void this.loadMessages())}async loadMessages(){if(this.transport?.listMessages){this.error=void 0;try{let e=await this.transport.listMessages({chat_group_id:this.channel,limit:100,direction:"asc"});this.messages=e.messages??[]}catch(e){this.error=e instanceof Error?e.message:String(e)}}}async sendMessage(e){let t=e.trim();if(!(!t||!this.transport?.appendMessage||this.sending)){this.sending=!0,this.error=void 0;try{await this.transport.appendMessage({chat_group_id:this.channel,role:"user",content:t}),await this.loadMessages()}catch(n){this.error=n instanceof Error?n.message:String(n)}finally{this.sending=!1}}}async handleChatMessage(e){if(!(!e||typeof e!="object"))switch(e.type){case"send":await this.sendMessage(e.text);return;case"open-conversation":this.channels.includes(e.key)&&(this.channel=e.key);return;case"new-chat":{let t=`#chat-${this.newChatCounter++}`;this.channels=[...this.channels,t],this.messages=[],this.channel=t;return}case"show-run":{let t=this.buildChatState().rows.find(n=>n.key===e.key);t?.kind==="assistant"&&t.runId&&this.dispatchEvent(new CustomEvent("escurel-open-run",{detail:{runId:t.runId},bubbles:!0,composed:!0}));return}case"open-wikilink":this.dispatchEvent(new CustomEvent("escurel-wikilink",{detail:e.wikilink,bubbles:!0,composed:!0}));return;case"review-draft":this.dispatchEvent(new CustomEvent("escurel-review-draft",{detail:{key:e.key,index:e.index},bubbles:!0,composed:!0}));return;default:return}}buildChatState(){return{status:"ready",recent:this.channels.map(e=>({key:e,title:e,when:""})),current:{key:this.channel,title:this.channel},rows:ld(this.messages),focus:[],canSend:!this.sending}}render(){return o`
      ${this.error?o`<div class="error-box">${this.error}</div>`:c}
      <div class="chat-host">
        <escurel-chat
          .state=${this.buildChatState()}
          @escurel-message=${e=>void this.handleChatMessage(e.detail)}
        ></escurel-chat>
      </div>
    `}};g([w({attribute:!1})],Fe.prototype,"transport",2),g([w({type:String})],Fe.prototype,"channel",2),g([w({type:Array})],Fe.prototype,"channels",2),g([v()],Fe.prototype,"messages",2),g([v()],Fe.prototype,"sending",2),g([v()],Fe.prototype,"error",2);customElements.get("escurel-chat-panel")||customElements.define("escurel-chat-panel",Fe);function dd(){return{setTimeout:(r,i)=>globalThis.setTimeout(r,i),clearTimeout:r=>globalThis.clearTimeout(r)}}var br=class{constructor(i={}){this.entries=new Map;this.inFlight=new Map;this.holdMs=i.holdMs??8e3,this.scheduler=i.scheduler??dd(),this.now=i.now??Date.now,this.onChange=i.onChange,this.onCommitted=i.onCommitted,this.onCommitError=i.onCommitError}get size(){return this.entries.size}get pending(){return[...this.entries.values()].map(({id:i,item:e,enqueuedAt:t,commitAt:n})=>({id:i,item:e,enqueuedAt:t,commitAt:n}))}has(i){return this.entries.has(i)}get(i){let e=this.entries.get(i);if(e)return{id:e.id,item:e.item,enqueuedAt:e.enqueuedAt,commitAt:e.commitAt}}enqueue(i,e,t){let n=this.entries.get(i);n&&this.scheduler.clearTimeout(n.timer);let s=this.now(),a=s+this.holdMs,l=this.scheduler.setTimeout(()=>{this.commitOne(i)},this.holdMs);this.entries.set(i,{id:i,item:e,enqueuedAt:s,commitAt:a,commitFn:t,timer:l}),this.emitChange()}undo(i){let e=this.entries.get(i);return e?(this.scheduler.clearTimeout(e.timer),this.entries.delete(i),this.emitChange(),!0):!1}async flushNow(){let e=[...this.entries.keys()].map(t=>this.commitOne(t));await Promise.all([...e,...this.inFlight.values()])}commitOne(i){let e=this.entries.get(i);if(!e)return this.inFlight.get(i)??Promise.resolve();this.scheduler.clearTimeout(e.timer),this.entries.delete(i),this.emitChange();let t=(async()=>{try{await e.commitFn(),this.onCommitted?.(e.id,e.item)}catch(n){this.onCommitError?.(e.id,e.item,n)}finally{this.inFlight.delete(i)}})();return this.inFlight.set(i,t),t}emitChange(){this.onChange?.(this.pending)}};var Us=600;function Ee(r){return typeof r=="string"?he(r,Us).trim():""}function gi(r){let i=(r.body??"").trim();if(r.label_skill!=="escurel:run")return i==="{}"||i==="[]"||i==="null"?"":he(i,Us);let e=Tt(r);switch(r.title){case"run-started":return"Run started.";case"run-attempt":{let t=Ee(e.outcome)||"ended",n=ar(e.started_at,e.ended_at),s=Ee(e.error);return`Attempt ${typeof e.attempt=="number"?e.attempt:"?"} ${t}${n?` after ${n}`:""}${s?`: ${s}`:"."}`}case"run-finished":{let t=Ee(e.status),n=Ee(e.summary)||Ee(e.reason)||Ee(e.error);return[`Run ${t?Ie(t):"finished"}.`,n].filter(Boolean).join(" ")}case"run-progress":{let t=Array.isArray(e.plan)?e.plan:[],n=t.filter(s=>s?.status==="completed").length;return t.length?`Progress: ${n} of ${t.length} steps done.`:"The agent reported progress."}case"run-inject":return Ee(e.text)?`Message to the agent: ${Ee(e.text)}`:"A message was sent to the agent.";default:return Ee(e.summary)||Ee(e.reason)}}function fi(r){let i=(r.body??"").trim();return i.startsWith("{")&&i!=="{}"}var cd=2500,Ks=9e4,ud=6,pd=2;function Dt(r){return typeof r!="string"?!1:r==="escurel"||r.startsWith("escurel:")||r.startsWith("escurel-")}function hd(r){return!Dt(r.id)&&r.backend?.kind==="markdown"&&r.capabilities?.writable===!0}function He(r,i,e){if(i){if(typeof i.title=="string"&&i.title.trim())return i.title.trim();if(typeof i.name=="string"&&i.name.trim())return i.name.trim()}return(e&&e.trim()||q(r)||je(r)||r).replace(/\.md$/i,"").replace(/[_-]+/g," ").replace(/\s+/g," ").trim().replace(/\b\w/g,n=>n.toUpperCase())}var T=class extends L{constructor(){super(...arguments);this.hideHeader=!1;this.holdMs=8e3;this.inlinePreview=!1;this.pushActive=!1;this.compactMobile=!1;this.tab="inbox";this.inbox={events:[],hasMore:!1};this.queueFilter="all";this.inboxFilter="all";this.mobileDetailOpen=!1;this.drafts=[];this.canListDrafts=!1;this.draftDiffsById={};this.draftDiffErrorsById={};this.committingDraftIds=new Set;this.stackMode=!1;this.stackQueueIds=[];this.stackSkippedIds=[];this.stackTotal=0;this.heldDecisions=[];this.log={events:[],hasMore:!1};this.logLabelFilter="escurel:run";this.logLabel="";this.skills=[];this.runtimes=[];this.loading=!1;this.errorMessage="";this.statusMessage="";this.candidatesByEvent={};this.candidatesLoadingByEvent={};this.ingestDocByEvent={};this.resolvedTitlesByPage={};this.assignDrafts={};this.canDismiss=!1;this.assistExpandedByEvent={};this.assistMode="search";this.spotlightQuery="";this.spotlightSkill="";this.spotlightResults=[];this.spotlightLoading=!1;this.spotlightTouched=!1;this.harnessMode="plan";this.triageTargetSelection={};this.assignedTargetSelection={};this.harnessTriageByEvent={};this.createSkillId="";this.createTitle="";this.createNotes="";this.createFields={};this.creating=!1;this.previewOpen=!1;this.previewLoading=!1;this.previewError="";this.triggerOpen=!1;this.triggerSkill="";this.triggeringEventKey="";this.triggeredRunByEvent={};this.draftDiffInFlight=new Set;this.candidateReqSeq=new Map;this.spotlightReqSeq=0;this.harnessPollStartedAt=new Map;this.isConnectedLive=!1;this.pendingPushRefresh=!1;this.decisionQueue=this.createDecisionQueue();this.onWindowKeydown=e=>{if(e.key==="Escape"){this.previewOpen?this.previewOpen=!1:this.stackMode&&(this.stackMode=!1);return}if(e.metaKey||e.ctrlKey||e.altKey||(typeof e.composedPath=="function"?e.composedPath():[e.target]).some(l=>l instanceof HTMLElement&&(l.tagName==="INPUT"||l.tagName==="TEXTAREA"||l.tagName==="SELECT"||l.isContentEditable)))return;let s=e.key.toLowerCase();if(s==="z"&&this.heldDecisions.length>0){e.preventDefault(),this.undoLastDecision();return}if(!this.stackMode)return;let a=this.currentStackDraft;if(a)if(s==="a"){e.preventDefault();let l=this.renderRoot.querySelector("escurel-draft-review");this.decideDraftInStack(a,"approve",l?.getEditedContent())}else s==="r"?(e.preventDefault(),this.decideDraftInStack(a,"discard")):s==="s"&&(e.preventDefault(),this.skipCurrentStackDraft())};this.onPageHide=()=>{this.decisionQueue.flushNow()}}get isMobileDetailOpen(){return!!(this.compactMobile&&this.mobileDetailOpen)}get isMobileApprovalOpen(){return!!(this.compactMobile&&this.mobileDetailOpen&&this.selectedDraftId)}closeMobileDetail(){if(!this.compactMobile||!this.mobileDetailOpen)return!1;this.mobileDetailOpen=!1,this.dispatchEvent(new CustomEvent("escurel-mobile-detail-close",{bubbles:!0,composed:!0})),this.dispatchEvent(new CustomEvent("escurel-mobile-approval-open",{detail:{open:!1},bubbles:!0,composed:!0}));let e=this.lastMobileRowKey;return e&&this.updateComplete.then(()=>{this.renderRoot.querySelector(`[data-draft-id="${e}"], [data-event-id="${e}"]`)?.focus()}),!0}emitMobileBack(){this.closeMobileDetail()}createDecisionQueue(){return new br({holdMs:this.holdMs,onChange:e=>{this.heldDecisions=e,e.length?(!this.lastHeldId||!e.some(t=>t.id===this.lastHeldId))&&(this.lastHeldId=e[e.length-1].id):this.lastHeldId=void 0,this.emitCountsChanged()},onCommitted:(e,t)=>{this.drafts=this.drafts.filter(s=>s.draft_id!==t.draft.draft_id);let n=new Set(this.committingDraftIds);n.delete(t.draft.draft_id),this.committingDraftIds=n,this.statusMessage=`${t.action==="approve"?"Approved":"Rejected"}: ${t.title}`,this.statusOpenPageId=void 0,this.emitCountsChanged()},onCommitError:(e,t,n)=>{let s=new Set(this.committingDraftIds);s.delete(t.draft.draft_id),this.committingDraftIds=s,this.drafts.some(l=>l.draft_id===t.draft.draft_id)||(this.drafts=[t.draft,...this.drafts]);let a=t.action==="approve"?"approve":"reject";this.errorMessage=`Failed to ${a} "${t.title}": ${oe(n)}`,this.emitCountsChanged()}})}static{this.styles=[N,Ne,ce,B`
      :host {
        display: flex;
        flex-direction: column;
        height: 100%;
        min-height: 0;
        container-type: inline-size;
        background: var(--vscode-editor-background, #ffffff);
        color: var(--vscode-foreground, #0f172a);
        font-family: var(--vscode-font-family);
      }

      header.panel-header {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
        padding: 10px 14px;
        background: var(--vscode-sideBar-background, #f8fafc);
        border-bottom: 1px solid var(--escurel-border);
      }

      .title {
        font-weight: 600;
        margin-right: auto;
      }

      .tabs {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 4px;
        padding: 6px 14px;
        border-bottom: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #f8fafc);
      }

      .tab-btn {
        background: transparent;
        border: 1px solid transparent;
        border-radius: 6px;
        padding: 4px 10px;
        color: var(--escurel-muted);
      }

      .tab-btn[aria-selected='true'] {
        color: var(--vscode-foreground, #0f172a);
        background: var(--vscode-editor-background, #ffffff);
        border-color: var(--escurel-border);
        font-weight: 600;
      }

      .tabs-spacer {
        margin-right: auto;
      }

      .tabs-actions {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
      }

      .runner-offline-btn {
        display: inline-flex;
        align-items: center;
        gap: 5px;
        padding: 3px 10px;
        border-radius: 999px;
        font-size: 0.82em;
        font-weight: 500;
        color: var(--vscode-charts-orange, var(--vscode-editorWarning-foreground, #b45309));
        background: color-mix(in srgb, currentColor 10%, transparent);
        border: 1px solid color-mix(in srgb, currentColor 32%, transparent);
        cursor: pointer;
      }

      .runner-offline-btn:hover {
        background: color-mix(in srgb, currentColor 16%, transparent);
      }

      .badge {
        display: inline-flex;
        align-items: center;
        padding: 2px 8px;
        border-radius: 999px;
        font-size: 0.76em;
        font-weight: 600;
        border: 1px solid var(--escurel-border);
        white-space: nowrap;
      }

      .badge.ok,
      .badge.warn,
      .badge.bad,
      .badge.accent,
      .badge.teal {
        background: color-mix(in srgb, currentColor 11%, transparent);
        border-color: color-mix(in srgb, currentColor 30%, transparent);
      }

      .badge.ok {
        color: var(--vscode-charts-green, #15803d);
      }
      .badge.warn {
        color: var(--vscode-charts-orange, var(--vscode-editorWarning-foreground, #b45309));
      }
      .badge.bad {
        color: var(--vscode-errorForeground, #b91c1c);
      }
      .badge.accent {
        color: var(--vscode-textLink-foreground, #1d4ed8);
      }
      .badge.teal {
        color: var(--vscode-textLink-foreground, #0b5d56);
      }

      .event-status-dot {
        display: inline-block;
        width: 6px;
        height: 6px;
        border-radius: 999px;
        background: currentColor;
        margin-right: 5px;
        flex: none;
      }

      .skill-pill {
        display: inline-flex;
        align-items: center;
        padding: 1px 7px;
        border-radius: 999px;
        font-size: 0.75em;
        font-weight: 500;
        color: var(--escurel-muted);
        border: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #f8fafc);
        white-space: nowrap;
      }

      .field {
        display: flex;
        flex-direction: column;
        gap: 4px;
      }

      .field label {
        font-size: 0.8em;
        font-weight: 600;
        color: var(--escurel-muted);
      }

      input[type='text'],
      select,
      textarea {
        font: inherit;
        padding: 6px 9px;
        border-radius: 7px;
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        background: var(--vscode-input-background, #ffffff);
        color: var(--vscode-input-foreground, #0f172a);
        box-sizing: border-box;
      }

      input[type='text']:focus,
      select:focus,
      textarea:focus {
        outline: 2px solid var(--vscode-focusBorder, #0b5d56);
        outline-offset: 0;
        border-color: var(--vscode-focusBorder, #0b5d56);
      }

      textarea {
        min-height: 60px;
        resize: vertical;
      }

      .drawer-actions {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
      }

      main.body {
        flex: 1;
        min-height: 0;
        overflow: hidden;
        display: flex;
        flex-direction: column;
      }

      main.body.log-view {
        overflow: auto;
        padding: 12px 14px;
        gap: 10px;
      }

      .banner-wrap {
        padding: 8px 14px 0;
        display: flex;
        flex-direction: column;
        gap: 6px;
        flex: none;
      }

      .banner {
        width: 100%;
        box-sizing: border-box;
        padding: 8px 11px;
        border-radius: 8px;
        border: 1px solid var(--escurel-border);
        font-size: 0.88em;
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
      }

      .banner.error {
        color: var(--vscode-errorForeground, #b91c1c);
        background: color-mix(in srgb, currentColor 10%, transparent);
        border-color: color-mix(in srgb, currentColor 28%, transparent);
      }

      .banner.ok {
        color: var(--vscode-textLink-foreground, #0b5d56);
        background: color-mix(in srgb, currentColor 12%, transparent);
        border-color: color-mix(in srgb, currentColor 32%, transparent);
      }

      .banner-actions button.link {
        text-decoration: none;
      }

      .banner-actions button.link[aria-label="Dismiss message"] {
        min-width: 36px;
        min-height: 36px;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        font-size: 1.15em;
        border-radius: 999px;
      }

      .banner-actions {
        display: flex;
        align-items: center;
        gap: 10px;
      }

      .inbox-tabpanel {
        flex: 1;
        min-height: 0;
        display: flex;
        flex-direction: column;
      }

      /* ── Master–Detail Split View ── */
      .triage-split {
        flex: 1;
        min-height: 0;
        overflow: hidden;
        display: grid;
        grid-template-columns: 300px minmax(0, 1fr);
      }

      .queue-pane {
        border-right: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #f8fafc);
        display: flex;
        flex-direction: column;
        min-height: 0;
        min-width: 0;
      }

      .queue-filters {
        display: flex;
        flex-wrap: wrap;
        gap: 4px;
        padding: 10px 10px 8px;
        border-bottom: 1px solid var(--escurel-border);
      }

      .filter-chip {
        font-size: 0.78em;
        font-weight: 500;
        padding: 3px 9px;
        border-radius: 999px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-editor-background, #ffffff);
        color: var(--escurel-muted);
      }

      .filter-chip[aria-pressed='true'] {
        background: color-mix(in srgb, var(--vscode-textLink-foreground, #0b6b63) 14%, transparent);
        border-color: color-mix(in srgb, var(--vscode-textLink-foreground, #0b6b63) 42%, transparent);
        color: var(--vscode-textLink-foreground, #084c46);
        font-weight: 600;
      }

      .queue-list {
        flex: 1;
        min-height: 0;
        overflow-y: auto;
        padding: 8px;
        display: flex;
        flex-direction: column;
        gap: 4px;
      }

      .inbox-row {
        width: 100%;
        text-align: left;
        padding: 9px 10px;
        border-radius: 8px;
        border: 1px solid transparent;
        background: transparent;
        color: inherit;
        display: flex;
        flex-direction: column;
        gap: 4px;
        cursor: pointer;
        box-sizing: border-box;
      }

      .inbox-row:hover {
        background: color-mix(in srgb, var(--vscode-foreground, #0f172a) 4%, transparent);
      }

      .inbox-row[aria-current='true'] {
        background: color-mix(
          in srgb,
          var(--vscode-textLink-foreground, #0b6b63) 14%,
          var(--vscode-editor-background, #ffffff)
        );
        border-color: color-mix(in srgb, var(--vscode-textLink-foreground, #0b6b63) 38%, transparent);
      }

      .row-top {
        display: flex;
        align-items: baseline;
        justify-content: space-between;
        gap: 8px;
        min-width: 0;
      }

      .row-title {
        font-weight: 600;
        font-size: 0.9em;
        color: var(--vscode-foreground, #0f172a);
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
        min-width: 0;
        flex: 1;
      }

      .row-date {
        font-size: 0.74em;
        color: var(--escurel-muted);
        white-space: nowrap;
        font-variant-numeric: tabular-nums;
        flex: none;
      }

      .row-bottom {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        min-width: 0;
      }

      .row-meta {
        font-size: 0.78em;
        color: var(--escurel-muted);
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
        min-width: 0;
      }

      .row-state {
        display: inline-flex;
        align-items: center;
        font-size: 0.73em;
        font-weight: 600;
        white-space: nowrap;
        flex: none;
      }

      .row-state.teal {
        color: var(--vscode-textLink-foreground, #0b6b63);
      }
      .row-state.warn {
        color: var(--vscode-charts-orange, var(--vscode-editorWarning-foreground, #b45309));
      }
      .row-state.ok {
        color: var(--vscode-charts-green, #15803d);
      }
      .row-state.accent {
        color: var(--vscode-textLink-foreground, #1d4ed8);
      }
      .row-state.bad {
        color: var(--vscode-errorForeground, #b91c1c);
      }

      .queue-more {
        margin-top: 4px;
        width: 100%;
      }

      /* ── Right Triage Canvas ── */
      .detail-pane {
        min-height: 0;
        min-width: 0;
        overflow-y: auto;
        padding: 20px 24px 28px;
      }

      .detail-inner {
        max-width: 760px;
        margin: 0 auto;
        display: flex;
        flex-direction: column;
        gap: 16px;
      }

      .detail-header {
        display: flex;
        flex-direction: column;
        gap: 6px;
      }

      .detail-title-row {
        display: flex;
        align-items: flex-start;
        justify-content: space-between;
        gap: 12px;
      }

      .detail-title {
        margin: 0;
        font-size: 1.25em;
        font-weight: 650;
        line-height: 1.3;
        overflow-wrap: anywhere;
      }

      .event-meta {
        font-size: 0.84em;
        color: var(--escurel-muted);
        display: flex;
        flex-wrap: wrap;
        gap: 6px;
        align-items: center;
      }

      .preview-block {
        padding: 12px 14px;
        border-radius: 10px;
        background: var(--vscode-sideBar-background, #f8fafc);
        border: 1px solid var(--escurel-border);
        display: flex;
        flex-direction: column;
        gap: 8px;
      }

      .event-body {
        margin: 0;
        font-size: 0.91em;
        line-height: 1.5;
        white-space: pre-wrap;
        overflow-wrap: anywhere;
      }

      .linked-doc-row {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
        font-size: 0.84em;
        color: var(--escurel-muted);
        padding-top: 4px;
        border-top: 1px solid var(--escurel-border);
      }

      .diag-line {
        font-size: 0.84em;
        color: var(--escurel-muted);
      }

      .section-label {
        font-size: 0.75rem;
        font-weight: 700;
        letter-spacing: 0.04em;
        text-transform: uppercase;
        color: var(--escurel-muted);
        margin: 0;
      }

      /* ── Assigned Card ── */
      .assigned-card {
        border: 1px solid var(--escurel-border);
        border-radius: 12px;
        padding: 14px 16px;
        background: var(--vscode-editor-background, #ffffff);
        display: flex;
        flex-direction: column;
        gap: 12px;
      }

      .assigned-head {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 10px;
      }

      .assigned-info {
        display: flex;
        flex-direction: column;
        gap: 4px;
        min-width: 0;
      }

      .assigned-title {
        font-weight: 600;
        font-size: 0.98em;
      }

      .assigned-run-row {
        border-top: 1px solid var(--escurel-border);
        padding-top: 10px;
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px 10px;
      }

      .assigned-run-row escurel-run-target {
        flex: 1 1 200px;
        min-width: 0;
      }

      .assigned-run-row escurel-run-target[expanded] {
        flex: 1 0 100%;
      }

      .assigned-run-actions {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
        flex: none;
      }

      /* ── Top Candidate Card ── */
      .candidate-primary {
        border: 1px solid color-mix(in srgb, var(--vscode-textLink-foreground, #0b5d56) 32%, var(--escurel-border));
        border-radius: 12px;
        padding: 15px 16px;
        background: color-mix(in srgb, var(--vscode-textLink-foreground, #0b5d56) 6%, var(--vscode-editor-background, #ffffff));
        display: flex;
        flex-direction: column;
        gap: 10px;
      }

      .candidate-head {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
      }

      .candidate-title-group {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
        min-width: 0;
      }

      .candidate-title {
        font-size: 1.02em;
        font-weight: 650;
        color: var(--vscode-foreground, #0f172a);
        overflow-wrap: anywhere;
      }

      .candidate-snippet {
        margin: 0;
        font-size: 0.87em;
        line-height: 1.45;
        color: var(--escurel-muted);
        display: -webkit-box;
        -webkit-line-clamp: 2;
        -webkit-box-orient: vertical;
        overflow: hidden;
      }

      .candidate-actions {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
      }

      .other-matches {
        border: 1px solid var(--escurel-border);
        border-radius: 10px;
        background: var(--vscode-editor-background, #ffffff);
        overflow: hidden;
      }

      .match-row {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 12px;
        padding: 10px 12px;
        border-top: 1px solid var(--escurel-border);
      }

      .match-row:first-child {
        border-top: 0;
      }

      .match-row-main {
        display: flex;
        flex-direction: column;
        gap: 2px;
        min-width: 0;
        flex: 1;
      }

      .match-row-title {
        display: flex;
        align-items: center;
        gap: 7px;
        min-width: 0;
      }

      .match-row-name {
        font-weight: 600;
        font-size: 0.9em;
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
        min-width: 0;
      }

      .match-row-snippet {
        font-size: 0.8em;
        color: var(--escurel-muted);
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
      }

      .match-row-actions {
        display: flex;
        align-items: center;
        gap: 6px;
        flex: none;
      }

      /* ── Harness Recommendation Card ── */
      .harness-card {
        border: 1px solid color-mix(in srgb, #1d4ed8 26%, var(--escurel-border));
        border-radius: 12px;
        padding: 13px 15px;
        background: color-mix(in srgb, #1d4ed8 4%, var(--vscode-editor-background, #ffffff));
        display: flex;
        flex-direction: column;
        gap: 8px;
      }

      .harness-card.failed {
        border-color: color-mix(in srgb, var(--vscode-errorForeground, #b91c1c) 38%, var(--escurel-border));
        background: color-mix(in srgb, var(--vscode-errorForeground, #b91c1c) 5%, var(--vscode-editor-background, #ffffff));
      }

      .harness-card.failed .section-label {
        color: var(--vscode-errorForeground, #b91c1c);
      }

      .harness-error-msg {
        margin: 0;
        font-size: 0.9em;
        line-height: 1.45;
        color: var(--vscode-errorForeground, #b91c1c);
        overflow-wrap: anywhere;
      }

      .harness-summary {
        font-size: 0.92em;
        line-height: 1.5;
      }

      .harness-summary :first-child {
        margin-top: 0;
      }

      .harness-summary :last-child {
        margin-bottom: 0;
      }

      .harness-steps {
        margin: 0;
        padding-left: 18px;
        font-size: 0.85em;
        color: var(--escurel-muted);
        display: flex;
        flex-direction: column;
        gap: 3px;
      }

      /* ── Guided Assignment Assistant ── */
      .assist-toggle {
        align-self: flex-start;
        background: transparent;
        border: 1px solid var(--escurel-border);
        color: var(--escurel-muted);
        font-size: 0.85em;
        font-weight: 500;
        padding: 5px 11px;
        border-radius: 8px;
      }

      .assist-toggle:hover {
        color: var(--vscode-foreground, #0f172a);
        background: var(--vscode-sideBar-background, #f8fafc);
      }

      .assist-box {
        border: 1px solid var(--escurel-border);
        border-radius: 12px;
        background: var(--vscode-editor-background, #ffffff);
        padding: 14px 16px;
        display: flex;
        flex-direction: column;
        gap: 12px;
      }

      .empty-match-lead {
        margin: 0;
        font-size: 0.92em;
        color: var(--escurel-muted);
      }

      .empty-match-lead strong {
        color: var(--vscode-foreground, #0f172a);
      }

      .segmented {
        display: inline-flex;
        flex-wrap: wrap;
        gap: 3px;
        padding: 3px;
        border-radius: 9px;
        background: var(--vscode-sideBar-background, #f8fafc);
        border: 1px solid var(--escurel-border);
        align-self: flex-start;
      }

      .seg-btn {
        border: 1px solid transparent;
        background: transparent;
        color: var(--escurel-muted);
        font-size: 0.83em;
        font-weight: 500;
        padding: 4px 11px;
        border-radius: 6px;
      }

      .seg-btn[aria-pressed='true'] {
        background: var(--vscode-editor-background, #ffffff);
        border-color: var(--escurel-border);
        color: var(--vscode-foreground, #0f172a);
        font-weight: 600;
        box-shadow: 0 1px 2px color-mix(in srgb, #0f172a 7%, transparent);
      }

      .spotlight-input {
        width: 100%;
      }

      .pill-row {
        display: flex;
        flex-wrap: wrap;
        gap: 5px;
      }

      .helper-note {
        font-size: 0.83em;
        color: var(--escurel-muted);
        margin: 0;
      }

      .loading-card {
        padding: 12px 14px;
        border-radius: 10px;
        border: 1px dashed var(--escurel-border);
        font-size: 0.87em;
        color: var(--escurel-muted);
      }

      .create-grid {
        display: grid;
        grid-template-columns: minmax(170px, 220px) minmax(0, 1fr);
        gap: 10px;
      }

      .create-grid .full-row {
        grid-column: 1 / -1;
      }

      .create-grid input[type='text'],
      .create-grid select,
      .create-grid textarea {
        width: 100%;
      }

      .inline-preview-backdrop {
        position: fixed;
        inset: 0;
        background: color-mix(in srgb, var(--vscode-foreground, #0f172a) 28%, transparent);
        display: flex;
        align-items: center;
        justify-content: center;
        padding: 20px;
        z-index: 40;
      }

      .inline-preview-card {
        width: min(640px, 100%);
        max-height: min(76vh, 620px);
        background: var(--vscode-editor-background, #ffffff);
        border: 1px solid var(--escurel-border);
        border-radius: 12px;
        box-shadow: 0 18px 48px color-mix(in srgb, var(--vscode-foreground, #0f172a) 18%, transparent);
        display: flex;
        flex-direction: column;
        overflow: hidden;
      }

      .inline-preview-head {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 10px;
        padding: 12px 16px;
        border-bottom: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #f8fafc);
      }

      .inline-preview-body {
        padding: 14px 16px;
        overflow: auto;
        display: flex;
        flex-direction: column;
        gap: 10px;
      }

      .inline-preview-pre {
        margin: 0;
        font-size: 0.88em;
        line-height: 1.5;
        white-space: pre-wrap;
        overflow-wrap: anywhere;
      }

      /* ── Event Log Rows ── */
      .filter-bar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
      }

      .rows {
        display: flex;
        flex-direction: column;
        gap: 10px;
        width: 100%;
        max-width: 960px;
        margin-inline: auto;
      }

      .event-card {
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        padding: 10px 12px;
        display: flex;
        flex-direction: column;
        gap: 6px;
        background: var(--vscode-editor-background, #ffffff);
      }

      .event-top {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 10px;
      }

      .event-title {
        font-weight: 600;
      }

      .event-actions {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
        margin-top: 2px;
      }

      details.event-details > summary {
        cursor: pointer;
        font-size: 0.82em;
        color: var(--escurel-muted);
      }

      details.event-details .details-grid {
        margin-top: 6px;
        font-size: 0.82em;
        color: var(--escurel-muted);
        display: flex;
        flex-direction: column;
        gap: 3px;
        overflow-wrap: anywhere;
      }

      .event-raw > summary {
        cursor: pointer;
        font-size: 0.84em;
        color: var(--escurel-muted);
      }

      .event-raw > pre {
        margin: 6px 0 0;
        white-space: pre-wrap;
        overflow-wrap: anywhere;
        font-size: 0.84em;
      }

      .empty-state {
        padding: 28px 16px;
        text-align: center;
        color: var(--escurel-muted);
        border: 1px dashed var(--escurel-border);
        border-radius: 10px;
      }

      .empty-state-margin {
        margin: 16px;
      }

      button {
        font: inherit;
        padding: 5px 11px;
        border-radius: 7px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-button-secondaryBackground);
        color: var(--vscode-button-secondaryForeground);
        cursor: pointer;
      }

      button.primary {
        background: var(--vscode-button-background, #0b6b63);
        color: var(--vscode-button-foreground, #ffffff);
        border-color: transparent;
        font-weight: 500;
      }

      button.ghost {
        background: transparent;
        border-color: transparent;
        color: var(--vscode-textLink-foreground, #0b6b63);
        padding: 4px 8px;
      }

      button.ghost:hover {
        background: color-mix(in srgb, #0b6b63 8%, transparent);
      }

      button.link {
        background: none;
        border: none;
        padding: 0;
        color: var(--vscode-textLink-foreground, #0b6b63);
        text-decoration: underline;
        font-weight: 500;
      }

      button.btn-delete {
        background: transparent;
        border-color: var(--escurel-border);
        color: var(--escurel-muted);
        font-size: 0.84em;
        padding: 3px 9px;
      }

      button.btn-delete:hover:not(:disabled) {
        color: var(--vscode-errorForeground, #b91c1c);
        border-color: color-mix(in srgb, var(--vscode-errorForeground, #b91c1c) 45%, transparent);
        background: color-mix(in srgb, var(--vscode-errorForeground, #b91c1c) 8%, transparent);
      }

      .detail-header-actions {
        display: flex;
        align-items: center;
        gap: 8px;
        flex: none;
      }

      button:disabled {
        opacity: 0.55;
        cursor: not-allowed;
      }

      @container (max-width: 780px) {
        .triage-split {
          grid-template-columns: 1fr;
          grid-template-rows: minmax(150px, 34%) minmax(0, 1fr);
          overflow: hidden;
          min-height: 0;
        }
        .queue-pane {
          border-right: 0;
          border-bottom: 1px solid var(--escurel-border);
          min-height: 0;
          overflow-y: auto;
          overflow-x: hidden;
        }
        .detail-pane {
          min-height: 0;
          overflow-y: auto;
          background: var(--escurel-surface, var(--vscode-editor-background, #fff));
          padding: 14px 14px 20px;
        }
        .match-row {
          flex-wrap: wrap;
        }
        .create-grid {
          grid-template-columns: 1fr;
        }
      }

      /* ── Unified Inbox: Top Filter Pills, Stack Mode, Undo Bar, Outbox Banner ── */
      .inbox-top-bar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        padding: 8px 14px;
        border-bottom: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #f8fafc);
        flex: none;
      }

      .inbox-filter-pills {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 5px;
      }

      .stack-launch-btn {
        font-size: 0.84em;
        font-weight: 600;
        padding: 4px 12px;
        border-radius: 10px;
        border: 1px solid var(--vscode-textLink-foreground, #0b5d56);
        color: var(--vscode-textLink-foreground, #0b5d56);
        background: transparent;
      }

      .stack-launch-btn:hover {
        background: color-mix(in srgb, var(--vscode-textLink-foreground, #0b5d56) 10%, transparent);
      }

      .outbox-banner {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        margin: 8px 14px 0;
        padding: 7px 11px;
        border-radius: 8px;
        border: 1px solid color-mix(in srgb, var(--vscode-textLink-foreground, #0b5d56) 30%, transparent);
        background: color-mix(in srgb, var(--vscode-textLink-foreground, #0b5d56) 8%, var(--vscode-editor-background, #ffffff));
        color: var(--vscode-foreground, #0f172a);
        font-size: 0.86em;
        flex: none;
      }

      .outbox-banner.needs-attention {
        border: 1px solid color-mix(in srgb, var(--vscode-editorWarning-foreground, #b45309) 42%, transparent);
        background: color-mix(in srgb, var(--vscode-editorWarning-foreground, #b45309) 14%, var(--vscode-editor-background, #ffffff));
        color: var(--vscode-editorWarning-foreground, #92400e);
      }

      .outbox-banner-text {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
        min-width: 0;
      }

      .group-count-badge {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        min-width: 18px;
        height: 18px;
        padding: 0 5px;
        border-radius: 999px;
        font-size: 0.72em;
        font-weight: 700;
        font-variant-numeric: tabular-nums;
        background: color-mix(in srgb, var(--vscode-textLink-foreground, #0b6b63) 16%, transparent);
        color: var(--vscode-textLink-foreground, #084c46);
        flex: none;
      }

      .conversation-group-panel {
        border: 1px solid var(--escurel-border);
        border-radius: 10px;
        padding: 10px 12px;
        background: var(--vscode-sideBar-background, #f8fafc);
        display: flex;
        flex-direction: column;
        gap: 6px;
      }

      .conversation-group-head {
        display: flex;
        align-items: center;
        gap: 8px;
        font-size: 0.82em;
        font-weight: 600;
        color: var(--vscode-foreground, #0f172a);
      }

      .conversation-peer-list {
        list-style: none;
        margin: 0;
        padding: 0;
        display: flex;
        flex-direction: column;
        gap: 4px;
      }

      .conversation-peer-item {
        display: flex;
        align-items: baseline;
        justify-content: space-between;
        gap: 10px;
        font-size: 0.84em;
        color: var(--escurel-muted);
      }

      .conversation-peer-title {
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
        min-width: 0;
      }

      .conversation-peer-time {
        font-size: 0.88em;
        white-space: nowrap;
        flex: none;
      }

      .draft-row-tag {
        display: inline-flex;
        align-items: center;
        padding: 0 6px;
        border-radius: 999px;
        font-size: 0.7em;
        font-weight: 700;
        border: 1px solid color-mix(in srgb, var(--vscode-textLink-foreground, #0b6b63) 36%, transparent);
        background: color-mix(in srgb, var(--vscode-textLink-foreground, #0b6b63) 14%, transparent);
        color: var(--vscode-textLink-foreground, #084c46);
        flex: none;
      }

      .undo-bar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 10px;
        padding: 9px 14px;
        border-radius: 8px;
        background: #0f172a;
        color: #f8fafc;
        font-size: 0.88em;
        margin: 8px 14px 0;
        flex: none;
      }

      .undo-bar button {
        background: #ffffff;
        color: #0f172a;
        border-color: transparent;
        font-weight: 600;
        padding: 3px 10px;
      }

      .stack-shell {
        flex: 1;
        min-height: 0;
        overflow-y: auto;
        padding: 16px 20px 28px;
        display: flex;
        flex-direction: column;
        gap: 14px;
        max-width: 820px;
        width: 100%;
        margin-inline: auto;
        box-sizing: border-box;
      }

      .stack-header {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 10px;
      }

      .stack-progress-track {
        width: 100%;
        height: 6px;
        border-radius: 999px;
        background: var(--vscode-sideBar-background, #e2e8f0);
        overflow: hidden;
      }

      .stack-progress-fill {
        height: 100%;
        background: #0b6b63;
        transition: width 160ms ease;
      }

      .stack-actions {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        padding-top: 8px;
        border-top: 1px solid var(--escurel-border);
      }

      .stack-shortcuts {
        font-size: 0.8em;
        color: var(--escurel-muted);
      }

      .stack-shortcuts kbd {
        display: inline-block;
        padding: 1px 5px;
        border-radius: 4px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #f8fafc);
        font-family: ui-monospace, SFMono-Regular, monospace;
        font-size: 0.92em;
        margin: 0 2px;
      }

      .stack-complete {
        border: 1px solid var(--escurel-border);
        border-radius: 12px;
        padding: 28px 20px;
        text-align: center;
        background: var(--vscode-sideBar-background, #f8fafc);
        display: flex;
        flex-direction: column;
        align-items: center;
        gap: 10px;
      }

      /* ── Material Design 3 mobile rules (48×48dp targets, 8dp gaps, rem scaling) ── */
      :host([compact-mobile]) {
        font-size: 1rem;
      }
      :host([compact-mobile]) .tabs {
        gap: 8px;
        padding: 8px 12px;
        flex-wrap: wrap;
      }
      :host([compact-mobile]) .tabs-actions {
        gap: 8px;
        flex-wrap: wrap;
      }
      :host([compact-mobile]) .tabs button,
      :host([compact-mobile]) .tabs-actions button,
      :host([compact-mobile]) button {
        min-height: 48px;
        min-width: 48px;
        padding: 10px 14px;
        font-size: 0.875rem;
        border-radius: 12px;
      }
      :host([compact-mobile]) .inbox-top-bar {
        padding: 8px 12px;
        gap: 8px;
      }
      :host([compact-mobile]) .inbox-filter-pills,
      :host([compact-mobile]) .queue-filters,
      :host([compact-mobile]) .pill-row,
      :host([compact-mobile]) .segmented,
      :host([compact-mobile]) .assist-tabs,
      :host([compact-mobile]) .detail-header-actions,
      :host([compact-mobile]) .banner-actions {
        gap: 8px;
        flex-wrap: wrap;
      }
      :host([compact-mobile]) .filter-chip,
      :host([compact-mobile]) .stack-launch-btn {
        min-height: 48px;
        min-width: 48px;
        padding: 10px 14px;
        font-size: 0.875rem;
        border-radius: 999px;
      }
      :host([compact-mobile]) .queue-list {
        gap: 8px;
        padding: 8px 12px;
      }
      :host([compact-mobile]) .inbox-row {
        min-height: 64px;
        padding: 12px 14px;
        gap: 8px;
        border-radius: 12px;
      }
      :host([compact-mobile]) .row-title {
        font-size: 1rem;
        line-height: 1.4;
        white-space: normal;
      }
      :host([compact-mobile]) .row-meta,
      :host([compact-mobile]) .detail-meta,
      :host([compact-mobile]) .helper-note {
        font-size: 0.875rem;
        line-height: 1.4;
      }
      :host([compact-mobile]) .row-state,
      :host([compact-mobile]) .row-date,
      :host([compact-mobile]) .status-pill,
      :host([compact-mobile]) .group-count-badge,
      :host([compact-mobile]) .draft-row-tag,
      :host([compact-mobile]) .chip,
      :host([compact-mobile]) .badge {
        font-size: 0.75rem;
        line-height: 1.3;
        min-height: 22px;
      }
      :host([compact-mobile]) .detail-title-row {
        flex-wrap: wrap;
        gap: 8px;
      }
      :host([compact-mobile]) .detail-title-row > * {
        min-width: 0;
        overflow-wrap: break-word;
      }
      :host([compact-mobile]) .segmented {
        display: flex;
        flex-wrap: wrap;
        gap: 8px;
        border: none;
        background: transparent;
        padding: 0;
      }
      :host([compact-mobile]) .segmented .seg-btn {
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        color: var(--vscode-foreground, #0f172a);
        background: var(--vscode-editor-background, #ffffff);
        border-radius: 12px;
      }
      :host([compact-mobile]) .segmented .seg-btn[aria-pressed='true'] {
        border-color: var(--vscode-focusBorder, #0b5d56);
        background: color-mix(in srgb, var(--vscode-focusBorder, #0b5d56) 14%, transparent);
        font-weight: 700;
      }
      :host([compact-mobile]) .triage-split:not(.mobile-detail-open) .inbox-row[aria-current='true'] {
        border-color: var(--escurel-border);
        background: var(--vscode-editor-background, #ffffff);
      }
      :host([compact-mobile]) .queue-list {
        overflow: visible;
        max-height: none;
        flex: none;
      }
      :host([compact-mobile]) .inbox-row {
        overflow: visible;
        flex: none;
      }
      :host([compact-mobile]) .row-bottom {
        flex-wrap: wrap;
      }
      :host([compact-mobile]) .spotlight-input,
      :host([compact-mobile]) input[type='text'],
      :host([compact-mobile]) input[type='search'],
      :host([compact-mobile]) textarea,
      :host([compact-mobile]) select {
        min-height: 48px;
        font-size: 1rem;
        padding: 10px 12px;
        border-radius: 12px;
      }
      :host([compact-mobile]) .detail-title {
        font-size: 1.25rem;
        line-height: 1.35;
      }
      :host([compact-mobile]) .detail-pane {
        padding: 16px 14px 28px;
      }
      /* Phone-only master -> detail navigation (Desktop & Sparrow unchanged) */
      :host([compact-mobile]) .triage-split {
        display: flex !important;
        flex-direction: column !important;
        flex: 1 1 auto;
        min-height: 0;
        overflow: hidden;
      }
      :host([compact-mobile]) .triage-split:not(.mobile-detail-open) .queue-pane {
        display: flex !important;
        flex: 1 1 auto !important;
        min-height: 0;
        overflow-y: auto !important;
        border-right: 0;
        border-bottom: 0;
      }
      :host([compact-mobile]) .triage-split:not(.mobile-detail-open) .detail-pane {
        display: none !important;
      }
      :host([compact-mobile]) .triage-split.mobile-detail-open .queue-pane {
        display: none !important;
      }
      :host([compact-mobile]) .triage-split.mobile-detail-open .detail-pane {
        display: block !important;
        flex: 1 1 auto !important;
        min-height: 0;
        overflow-y: auto !important;
        padding: 12px 14px 28px;
      }
      :host([compact-mobile]) .mobile-detail-back-bar {
        display: flex;
        align-items: center;
        margin-bottom: 10px;
      }
      :host([compact-mobile]) .mobile-detail-back-btn {
        display: inline-flex;
        align-items: center;
        gap: 6px;
        min-height: 48px;
        padding: 8px 12px;
        font-size: 0.9375rem;
        font-weight: 600;
        border-radius: 12px;
        border: 1px solid var(--escurel-border);
        background: transparent;
        color: var(--vscode-foreground, #0f172a);
      }
      :host([compact-mobile]) .detail-title {
        font-family: var(--font-display, Georgia, serif);
      }
      :host([compact-mobile]) .queue-list {
        flex: 1 1 auto;
        overflow-y: auto;
        max-height: none;
      }
      :host([compact-mobile]) button.btn-delete {
        color: var(--vscode-errorForeground, #b91c1c);
        border-color: color-mix(in srgb, var(--vscode-errorForeground, #b91c1c) 45%, transparent);
      }
      :host([compact-mobile]) .banner.error {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        font-size: 0.875rem;
      }
    `]}connectedCallback(){super.connectedCallback(),this.isConnectedLive=!0,window.addEventListener("keydown",this.onWindowKeydown),window.addEventListener("pagehide",this.onPageHide)}disconnectedCallback(){this.isConnectedLive=!1,window.removeEventListener("keydown",this.onWindowKeydown),window.removeEventListener("pagehide",this.onPageHide),this.decisionQueue.flushNow(),this.spotlightTimer&&(clearTimeout(this.spotlightTimer),this.spotlightTimer=void 0),this.harnessPollTimer&&(clearInterval(this.harnessPollTimer),this.harnessPollTimer=void 0),this.copiedTimer&&(clearTimeout(this.copiedTimer),this.copiedTimer=void 0),super.disconnectedCallback()}willUpdate(e){if(e.has("holdMs")&&this.decisionQueue.size===0&&(this.decisionQueue=this.createDecisionQueue()),e.has("initialDraftId")&&this.initialDraftId){let t=this.initialDraftId.trim();t&&(this.tab="inbox",this.stackMode=!1,this.inboxFilter==="captures"&&(this.inboxFilter="all"),this.selectedDraftId=t,this.selectedEventId=void 0)}}updated(e){if(e.has("pushActive")&&(this.pushActive?this.stopHarnessPolling():this.hasActiveHarnessTriage()&&this.startHarnessPolling()),e.has("transport")&&this.transport&&this.transport!==this.lastTransport&&(this.lastTransport=this.transport,this.draftDiffInFlight.clear(),queueMicrotask(()=>void this.refresh())),e.has("initialEventId")&&this.initialEventId&&this.selectEventById(this.initialEventId),e.has("initialDraftId")&&this.initialDraftId){let n=this.initialDraftId.trim();n&&this.ensureDraftDiff(n)}let t=e;if(!this.stackMode&&(t.has("selectedDraftId")||t.has("drafts")||t.has("heldDecisions")||t.has("inboxFilter"))){let n=this.selectedDraft;n&&this.ensureDraftDiff(n.draft_id)}}notifyPushEvent(e){if(!this.transport)return;let t=e?.label_skill??"";if(t==="escurel:run"||t==="escurel:triage-helper"){this.hasActiveHarnessTriage()&&this.pollHarnessStates(),this.tab==="log"&&this.loadEventLog(!1).catch(n=>{this.errorMessage=n instanceof Error?n.message:String(n)});return}if(this.loading){this.pendingPushRefresh=!0;return}this.refresh()}selectEventById(e){let t=e.trim();t&&(this.tab="inbox",this.stackMode=!1,this.initialEventId=t,this.inboxFilter=this.inboxFilter==="approvals"?"all":this.inboxFilter,this.queueFilter="all",this.selectedDraftId=void 0,this.visibleInboxEvents.some(n=>n.event_id===t)?this.selectEvent(t):this.selectedEventId=t)}selectDraftById(e){let t=e.trim();t&&(this.tab="inbox",this.stackMode=!1,this.initialDraftId=t,this.inboxFilter==="captures"&&(this.inboxFilter="all"),this.selectedDraftId=t,this.selectedEventId=void 0,this.ensureDraftDiff(t))}reportError(e){this.errorMessage=e}showNotice(e,t){this.statusMessage=e,this.statusOpenPageId=t}get visibleInboxEvents(){return this.inbox.events.filter(e=>!Kt(e))}get visibleDrafts(){let e=new Set(this.heldDecisions.map(t=>t.id));return this.drafts.filter(t=>!e.has(t.draft_id)&&!this.committingDraftIds.has(t.draft_id))}get groupedCaptures(){return mt(this.visibleInboxEvents)}get filteredGroups(){let e=this.groupedCaptures;return this.queueFilter==="unassigned"?e.filter(t=>t.events.some(n=>!n.instance_page_id)):this.queueFilter==="assigned"?e.filter(t=>t.events.every(n=>!!n.instance_page_id)):e}get filteredQueueEvents(){return this.filteredGroups.map(e=>e.events[0])}get selectedDraft(){let e=this.visibleDrafts;if(e.length){if(this.selectedDraftId){let t=e.find(n=>n.draft_id===this.selectedDraftId);if(t)return t}if(this.inboxFilter==="approvals"||this.inboxFilter==="all"&&!this.selectedEventId&&this.filteredGroups.length===0)return e[0]}}get selectedGroup(){let e=this.filteredGroups;if(e.length){if(this.selectedEventId){let t=e.find(n=>n.eventIds.includes(this.selectedEventId));if(t)return t}return e[0]}}get selectedEvent(){return this.selectedGroup?.events[0]}get currentStackDraft(){let e=new Map(this.visibleDrafts.map(t=>[t.draft_id,t]));for(let t of this.stackQueueIds){let n=e.get(t);if(n)return n}}get userSkills(){return this.skills.filter(e=>!Dt(e.id))}get writableSkills(){return this.skills.filter(hd)}async refresh(){if(this.transport){this.loading=!0,this.errorMessage="",this.candidatesByEvent={},this.ingestDocByEvent={};try{let[e,t,n]=await Promise.all([this.transport.listRuntimes?this.transport.listRuntimes().catch(()=>({runtimes:[]})):Promise.resolve({runtimes:[]}),this.transport.listSkills?this.transport.listSkills().catch(()=>[]):Promise.resolve([]),this.transport.listTools?this.transport.listTools().catch(()=>[]):Promise.resolve([]),this.loadInbox(!1),this.tab==="log"?this.loadEventLog(!1):Promise.resolve()]);if(this.runtimes=e.runtimes??[],this.skills=t??[],this.canDismiss=n.includes("dismiss_event"),this.canListDrafts=!!this.transport.listDrafts&&(n.length===0||n.includes("list_drafts")),this.canListDrafts?await this.loadDrafts():this.drafts=[],this.syncSelection(),this.syncHarnessStatesFromInbox(),this.selectedDraft)this.ensureDraftDiff(this.selectedDraft.draft_id);else{let s=this.selectedEvent;s&&(this.syncCreateFormForEvent(s),s.instance_page_id?this.ensureTitleForPage(s.instance_page_id):this.ensureCandidates(s))}this.prefetchCandidates(),this.emitCountsChanged()}catch(e){this.errorMessage=e instanceof Error?e.message:String(e)}finally{this.loading=!1,this.pendingPushRefresh&&(this.pendingPushRefresh=!1,queueMicrotask(()=>void this.refresh()))}}}async loadDrafts(){if(this.transport?.listDrafts)try{let t=(await this.transport.listDrafts()??[]).filter(n=>!n.status||n.status==="open");this.drafts=t}catch{}}async ensureDraftDiff(e){if(!(!this.transport?.diffDraft||!e)&&!(this.draftDiffsById[e]||this.draftDiffErrorsById[e]||this.draftDiffInFlight.has(e))){this.draftDiffInFlight.add(e);try{let t=await this.transport.diffDraft(e);this.draftDiffsById={...this.draftDiffsById,[e]:t}}catch(t){this.draftDiffErrorsById={...this.draftDiffErrorsById,[e]:oe(t)}}finally{this.draftDiffInFlight.delete(e)}}}selectDraft(e){this.selectedDraftId=e,this.selectedEventId=void 0,this.confirmDismissId=void 0,this.compactMobile&&(this.lastMobileRowKey=e,this.mobileDetailOpen=!0,this.dispatchEvent(new CustomEvent("escurel-mobile-detail-open",{bubbles:!0,composed:!0})),this.dispatchEvent(new CustomEvent("escurel-mobile-approval-open",{detail:{open:!0},bubbles:!0,composed:!0}))),this.ensureDraftDiff(e)}setInboxFilter(e){this.inboxFilter=e,this.confirmDismissId=void 0;let t=this.visibleDrafts,n=this.filteredGroups;if(e==="approvals"){if(this.selectedEventId=void 0,this.selectedDraftId&&t.some(a=>a.draft_id===this.selectedDraftId))return;t[0]?this.selectDraft(t[0].draft_id):this.selectedDraftId=void 0;return}if(e==="captures"){if(this.selectedDraftId=void 0,this.selectedEventId&&n.some(l=>l.eventIds.includes(this.selectedEventId)))return;let a=n[0]?.events[0];a?this.selectEvent(a.event_id):this.selectedEventId=void 0;return}if(this.selectedDraftId&&t.some(a=>a.draft_id===this.selectedDraftId))return;if(this.selectedEventId&&n.some(a=>a.eventIds.includes(this.selectedEventId))){this.selectedDraftId=void 0;return}let s=n[0]?.events[0];s?this.selectEvent(s.event_id):t[0]?this.selectDraft(t[0].draft_id):(this.selectedDraftId=void 0,this.selectedEventId=void 0)}setQueueFilter(e){this.queueFilter=e,this.confirmDismissId=void 0;let t=this.filteredGroups;if(!(this.selectedEventId&&t.some(n=>n.eventIds.includes(this.selectedEventId)))&&!this.selectedDraftId){let n=t[0]?.events[0];n?this.selectEvent(n.event_id):this.selectedEventId=void 0}}startReviewStack(){let e=this.visibleDrafts.map(t=>t.draft_id);e.length&&(this.stackQueueIds=e,this.stackSkippedIds=[],this.stackTotal=e.length,this.stackMode=!0,this.tab="inbox",this.ensureDraftDiff(e[0]))}decideDraftWithUndo(e,t,n){if(!this.transport){this.errorMessage="No transport connected; cannot decide draft.";return}if(this.decisionQueue.has(e.draft_id)||this.committingDraftIds.has(e.draft_id))return;let a=this.visibleDrafts.findIndex(d=>d.draft_id===e.draft_id),l=ze(e).headline;if(this.errorMessage="",this.stackMode&&(this.stackQueueIds=this.stackQueueIds.filter(d=>d!==e.draft_id),this.stackSkippedIds=this.stackSkippedIds.filter(d=>d!==e.draft_id)),this.lastHeldId=e.draft_id,this.decisionQueue.enqueue(e.draft_id,{draft:e,action:t,...n?{editedContent:n}:{},title:l},async()=>{if(!this.transport)throw new Error("No transport connected; cannot commit draft decision.");this.committingDraftIds=new Set([...this.committingDraftIds,e.draft_id]);let d=t==="approve"?await this.transport.promoteDraft(e.draft_id,n?{content:n}:void 0):await this.transport.discardDraft(e.draft_id);if(d?.ok===!1)throw new Error(or(d,`The draft could not be ${t==="approve"?"approved":"rejected"}.`))}),this.stackMode){let d=this.currentStackDraft;d&&this.ensureDraftDiff(d.draft_id)}else{let d=this.visibleDrafts;if(d.length>0&&this.inboxFilter!=="captures"){let p=d[Math.min(a>=0?a:0,d.length-1)];this.selectedDraftId=p.draft_id,this.selectedEventId=void 0,this.ensureDraftDiff(p.draft_id)}else this.syncSelection(),this.compactMobile&&d.length===0&&this.emitMobileBack()}}decideDraftInStack(e,t,n){this.decideDraftWithUndo(e,t,n)}skipCurrentStackDraft(){let e=this.currentStackDraft;if(!e)return;let t=this.stackQueueIds.filter(s=>s!==e.draft_id);this.stackQueueIds=t,this.stackSkippedIds.includes(e.draft_id)||(this.stackSkippedIds=[...this.stackSkippedIds,e.draft_id]);let n=this.currentStackDraft;n&&this.ensureDraftDiff(n.draft_id)}undoLastDecision(){let e=this.lastHeldId??this.heldDecisions[this.heldDecisions.length-1]?.id;!e||!this.decisionQueue.undo(e)||(this.stackMode?this.stackQueueIds=[e,...this.stackQueueIds.filter(n=>n!==e)]:(this.selectedDraftId=e,this.selectedEventId=void 0,this.inboxFilter==="captures"&&(this.inboxFilter="all")),this.ensureDraftDiff(e))}syncSelection(){let e=this.visibleDrafts;if(this.initialDraftId&&e.some(s=>s.draft_id===this.initialDraftId)){this.selectedDraftId=this.initialDraftId,this.selectedEventId=void 0,this.inboxFilter==="captures"&&(this.inboxFilter="all");return}if(this.selectedDraftId&&e.some(s=>s.draft_id===this.selectedDraftId))return;if(this.inboxFilter==="approvals"&&e.length>0){this.selectedDraftId=e[0].draft_id,this.selectedEventId=void 0;return}this.selectedDraftId=void 0;let t=this.visibleInboxEvents;if(this.initialEventId&&t.some(s=>s.event_id===this.initialEventId)){this.selectedEventId=this.initialEventId;return}if(this.selectedEventId&&t.some(s=>s.event_id===this.selectedEventId))return;let n=t.find(s=>!s.instance_page_id);this.selectedEventId=n?.event_id??t[0]?.event_id,!this.selectedEventId&&e.length>0&&this.inboxFilter!=="captures"&&(this.selectedDraftId=e[0].draft_id)}syncHarnessStatesFromInbox(){let e=!1,t={...this.harnessTriageByEvent};for(let n of this.inbox.events){let s=Kt(n);if(s){if(!t[s]){let a=n.provenance?.manual;t[s]={helperEventId:n.event_id,...n.run_id?{runId:n.run_id}:{},mode:a?.mode==="run"?"run":"plan",...a?.harness?{harness:a.harness}:{},status:n.status==="processed"?"completed":"queued",steps:[],suggestedCandidates:[]}}(t[s].status==="queued"||t[s].status==="running")&&(e=!0,this.harnessPollStartedAt.has(s)||this.harnessPollStartedAt.set(s,Date.now()))}}this.harnessTriageByEvent=t,e&&(this.startHarnessPolling(),this.pollHarnessStates())}async loadRows(e,t,n){let s=await n(t?e.cursor:void 0),a=new Map((t?e.events:[]).map(d=>[d.event_id,d])),l=d=>(d.events??[]).forEach(p=>a.set(p.event_id,p));for(l(s);!t&&a.size<e.events.length&&s.has_more&&s.next_cursor;)s=await n(s.next_cursor),l(s);return{events:[...a.values()],...s.next_cursor?{cursor:s.next_cursor}:{},hasMore:!!(s.has_more&&s.next_cursor)}}emitCountsChanged(){let e=mt(this.visibleInboxEvents.filter(n=>!n.instance_page_id)).length,t=this.visibleDrafts.length;this.dispatchEvent(new CustomEvent("escurel-counts-changed",{detail:{inbox:e+t,drafts:t,captures:e},bubbles:!0,composed:!0}))}async loadInbox(e){if(!this.transport?.listInbox)return;let t=e?this.diagnostics:void 0;this.inbox=await this.loadRows(this.inbox,e,async n=>{let s=await this.transport.listInbox({include_diagnostics:!0,limit:50,...n?{cursor:n}:{}});return s.diagnostics&&(t={...s.diagnostics,events:{...t?.events,...s.diagnostics.events}}),s}),this.diagnostics=t,this.emitCountsChanged()}async loadEventLog(e){if(!this.transport?.listEvents)return;let t=this.logLabelFilter.trim()||"escurel:run",n=t===this.logLabel?this.log:{events:[],hasMore:!1},s=await this.loadRows(n,e,a=>this.transport.listEvents({label_skill:t,newest_first:!0,include_system:!0,limit:50,...a?{cursor:a}:{}}));this.logLabel=t,this.log=s}async ensureTitleForPage(e){if(!(!e||this.resolvedTitlesByPage[e]||!this.transport?.expand))try{let t=await this.transport.expand(e),n=He(e,t.frontmatter,t.page?.slug);this.resolvedTitlesByPage={...this.resolvedTitlesByPage,[e]:{title:n,skill:t.page?.skill??e.split("/")[2]??""}}}catch{}}async findCandidatesForEvent(e){let t=this.transport;if(!t)return[];let n=[],s=Mr(`${e.title??""}
${e.body??""}`).slice(0,4);if(s.length&&t.resolve){let f=await Promise.all(s.map(async m=>{try{let x=await t.resolve(`[[${m}]]`);return!x.exists||!x.page?.page_id?null:{pageId:x.page.page_id,title:He(x.page.page_id,void 0,x.page.slug),skill:x.page.skill}}catch{return null}}));for(let m of f)m&&n.push(m)}let a,l=Ui(e);if(l){let f,m=e.label_skill||"document";if(t.expand)try{let x=await t.expand(l);f=He(l,x.frontmatter,x.page?.slug),m=x.page?.skill??m}catch{}f&&(a={pageId:l,title:f,skill:m},this.ingestDocByEvent={...this.ingestDocByEvent,[e.event_id]:a},this.resolvedTitlesByPage={...this.resolvedTitlesByPage,[l]:{title:f,skill:m}})}let d=[],p=ji(e);if(p&&t.search)try{d=(await t.search(p,{k:8,page_kind:"instance"}))?.hits??[]}catch{d=[]}let h=Ki(e,d,{wikilinkPages:n,...a?{ingestDoc:a}:{}}),u={};for(let f of h)this.resolvedTitlesByPage[f.pageId]||(u[f.pageId]={title:f.title,skill:f.skill});return Object.keys(u).length&&(this.resolvedTitlesByPage={...this.resolvedTitlesByPage,...u}),h}async ensureCandidates(e){if(!this.transport||e.instance_page_id||this.candidatesByEvent[e.event_id]!==void 0||this.candidatesLoadingByEvent[e.event_id])return;let t=(this.candidateReqSeq.get(e.event_id)??0)+1;this.candidateReqSeq.set(e.event_id,t),this.candidatesLoadingByEvent={...this.candidatesLoadingByEvent,[e.event_id]:!0};try{let n=await this.findCandidatesForEvent(e);if(this.candidateReqSeq.get(e.event_id)!==t)return;this.candidatesByEvent={...this.candidatesByEvent,[e.event_id]:n}}finally{this.candidateReqSeq.get(e.event_id)===t&&(this.candidatesLoadingByEvent={...this.candidatesLoadingByEvent,[e.event_id]:!1})}}async prefetchCandidates(){let e=this.visibleInboxEvents.filter(s=>!s.instance_page_id&&this.candidatesByEvent[s.event_id]===void 0).slice(0,ud),t=0,n=async()=>{for(;this.isConnectedLive&&t<e.length;){let s=e[t++];await this.ensureCandidates(s)}};await Promise.all(Array.from({length:Math.min(pd,e.length)},()=>n()))}selectEvent(e){if(this.selectedEventId===e&&!this.selectedDraftId){this.compactMobile&&!this.mobileDetailOpen&&(this.mobileDetailOpen=!0,this.dispatchEvent(new CustomEvent("escurel-mobile-detail-open",{bubbles:!0,composed:!0})));return}this.selectedDraftId=void 0,this.selectedEventId=e,this.confirmDismissId=void 0,this.spotlightQuery="",this.spotlightSkill="",this.spotlightResults=[],this.spotlightTouched=!1,this.compactMobile&&(this.lastMobileRowKey=e,this.mobileDetailOpen=!0,this.dispatchEvent(new CustomEvent("escurel-mobile-detail-open",{bubbles:!0,composed:!0})),this.dispatchEvent(new CustomEvent("escurel-mobile-approval-open",{detail:{open:!1},bubbles:!0,composed:!0}))),this.copiedForEvent=void 0;let t=this.visibleInboxEvents.find(n=>n.event_id===e);t&&(this.syncCreateFormForEvent(t),t.instance_page_id?this.ensureTitleForPage(t.instance_page_id):this.ensureCandidates(t))}onQueueKey(e){if(e.key!=="ArrowDown"&&e.key!=="ArrowUp")return;let t=this.filteredQueueEvents;if(!t.length)return;let n=Math.max(0,t.findIndex(l=>l.event_id===this.selectedEvent?.event_id)),s=e.key==="ArrowDown"?Math.min(t.length-1,n+1):Math.max(0,n-1),a=t[s];a&&(e.preventDefault(),this.selectEvent(a.event_id),this.updateComplete.then(()=>{this.renderRoot.querySelector(`.inbox-row[data-event-id="${CSS.escape(a.event_id)}"]`)?.focus()}))}syncCreateFormForEvent(e){if(this.createInitEventId===e.event_id)return;this.createInitEventId=e.event_id;let t=this.writableSkills,n=t.find(a=>a.id===e.label_skill)??t.find(a=>a.id==="note")??t[0];this.createSkillId=n?.id??"",this.createTitle=e.title?.trim()??"",this.createNotes=st(e,400);let s={};for(let a of n?.fields??[])a.required&&a.kind==="enum"&&a.values?.length&&(s[a.name]=a.values[0]);this.createFields=s}onCreateSkillChange(e){this.createSkillId=e;let t=this.writableSkills.find(s=>s.id===e),n={};for(let s of t?.fields??[])s.required&&s.kind==="enum"&&s.values?.length&&(n[s.name]=this.createFields[s.name]||s.values[0]);this.createFields=n}scheduleSpotlightSearch(){if(this.spotlightTimer&&clearTimeout(this.spotlightTimer),this.spotlightTouched=!0,!this.spotlightQuery.trim()&&!this.spotlightSkill){this.spotlightResults=[],this.spotlightLoading=!1;return}this.spotlightTimer=setTimeout(()=>{this.runSpotlightSearch()},200)}async runSpotlightSearch(){if(!this.transport)return;let e=++this.spotlightReqSeq,t=this.spotlightQuery.trim(),n=this.spotlightSkill;this.spotlightLoading=!0;try{let s=[];if(t&&this.transport.search?s=((await this.transport.search(t,{k:10,page_kind:"instance",...n?{skill:n}:{}}))?.hits??[]).filter(l=>l.page_kind!=="skill"&&!Dt(l.skill)).reduce((l,d)=>(l.some(p=>p.pageId===d.page_id)||l.push({pageId:d.page_id,title:He(d.page_id,d.frontmatter_excerpt,d.slug),skill:d.skill,snippet:(d.snippet??"").replace(/\s+/g," ").trim()}),l),[]):n&&this.transport.listInstances&&(s=((await this.transport.listInstances(n))?.instances??[]).slice(0,20).map(l=>({pageId:l.page_id,title:He(l.page_id,l.frontmatter),skill:l.skill||n,snippet:typeof l.frontmatter?.summary=="string"?l.frontmatter.summary.trim():""}))),e!==this.spotlightReqSeq)return;this.spotlightResults=s}catch{if(e!==this.spotlightReqSeq)return;this.spotlightResults=[]}finally{e===this.spotlightReqSeq&&(this.spotlightLoading=!1)}}async guard(e){this.errorMessage="";try{await e()}catch(t){this.errorMessage=oe(t)}}async switchTab(e){this.tab=e,e==="log"&&await this.guard(()=>this.loadEventLog(!1))}onTabKey(e){let t=this.tab==="inbox"?"log":"inbox",n={ArrowRight:t,ArrowLeft:t,Home:"inbox",End:"log"}[e.key];n&&(e.preventDefault(),this.switchTab(n),this.updateComplete.then(()=>this.renderRoot.querySelector(`#tab-${n}`)?.focus()))}async assignTarget(e,t,n){let s=t.trim();if(!s){this.errorMessage="Choose a record before assigning.";return}if(!this.transport?.assignEvent){this.errorMessage="This transport does not support assign_event.";return}let a=this.groupedCaptures.find(d=>d.eventIds.includes(e)),l=a?a.eventIds:[e];this.assigningId=e,this.errorMessage="";try{let d=await Promise.allSettled(l.map(x=>this.transport.assignEvent(x,s))),p=d.filter(x=>x.status==="fulfilled").length,h=d.filter(x=>x.status==="rejected").map(x=>oe(x.reason));if(p===0){this.errorMessage=h[0]||"Could not assign event.";return}for(let x of l){let k=this.harnessTriageByEvent[x];k?.helperEventId&&this.transport.assignEvent(k.helperEventId,s).catch(()=>{})}this.lastCaptured=void 0;let u=n||this.resolveTargetLabel(s);h.length>0?(this.errorMessage=`Assigned ${p} of ${l.length}; ${h.length} failed: ${h[0]}`,this.statusMessage=""):this.statusMessage=l.length>1?`Assigned ${p} events to ${u}.`:`Assigned to ${u}.`,this.statusOpenPageId=s;let f={...this.assignDrafts};for(let x of l)f[x]="";this.assignDrafts=f,await this.loadInbox(!1);let m=this.visibleInboxEvents.find(x=>!x.instance_page_id&&!l.includes(x.event_id));this.selectedEventId=m?.event_id??this.visibleInboxEvents[0]?.event_id,m&&(this.syncCreateFormForEvent(m),this.ensureCandidates(m))}catch(d){this.errorMessage=d instanceof Error?d.message:String(d)}finally{this.assigningId=void 0}}async dismissInboxEvent(e){if(!this.transport?.dismissEvent){this.errorMessage="This transport does not support dismiss_event.";return}let t=this.groupedCaptures.find(s=>s.eventIds.includes(e.event_id)),n=t?t.eventIds:[e.event_id];this.dismissingId=e.event_id,this.errorMessage="";try{let s=await Promise.allSettled(n.map(p=>this.transport.dismissEvent(p))),a=s.filter(p=>p.status==="fulfilled").length,l=s.filter(p=>p.status==="rejected").map(p=>oe(p.reason));if(this.confirmDismissId=void 0,a===0){this.errorMessage=l[0]||"Could not dismiss event.";return}for(let p of n){let h=this.harnessTriageByEvent[p];h?.helperEventId&&this.transport.dismissEvent(h.helperEventId).catch(()=>{})}l.length>0?(this.errorMessage=`Dismissed ${a} of ${n.length}; ${l.length} failed: ${l[0]}`,this.statusMessage=""):this.statusMessage=n.length>1?`Dismissed ${a} events from "${e.title||e.event_id}".`:`Dismissed "${e.title||e.event_id}".`,this.statusOpenPageId=void 0,this.lastCaptured=void 0,await this.loadInbox(!1);let d=this.visibleInboxEvents.find(p=>!p.instance_page_id&&!n.includes(p.event_id));this.selectedEventId=d?.event_id??this.visibleInboxEvents[0]?.event_id,d&&(this.syncCreateFormForEvent(d),this.ensureCandidates(d))}catch(s){this.errorMessage=s instanceof Error?s.message:String(s),this.confirmDismissId=void 0}finally{this.dismissingId=void 0}}async createAndAssign(e){if(!this.transport?.updatePage||!this.transport?.assignEvent){this.errorMessage="This transport does not support creating and assigning records.";return}let t=this.writableSkills.find(s=>s.id===this.createSkillId);if(!t){this.errorMessage="Choose a writable skill first.";return}let n=this.createTitle.trim();if(!n){this.errorMessage="Enter a title for the new record.";return}this.creating=!0,this.errorMessage="";try{let s=this.ingestDocByEvent[e.event_id]?.pageId,a=Xi(t,{title:n,summary:this.createNotes,fieldValues:this.createFields,event:e,...s?{linkedDocPageId:s}:{}});await this.transport.updatePage(a.pageId,a.content,""),this.resolvedTitlesByPage={...this.resolvedTitlesByPage,[a.pageId]:{title:n,skill:t.id}},this.candidatesByEvent={},await this.assignTarget(e.event_id,a.pageId,n)}catch(s){this.errorMessage=s instanceof Error?s.message:String(s)}finally{this.creating=!1}}async askHarnessToTriage(e){if(!this.transport?.captureEvent){this.errorMessage="This transport does not support capture_event.";return}let t=this.skills.find(n=>n.id===e.label_skill&&!Dt(n.id))?.id||this.userSkills[0]?.id||e.label_skill;if(!t){this.errorMessage="No skill available to run a triage harness.";return}this.harnessStartingFor=e.event_id,this.errorMessage="";try{let n=this.skills.find(h=>h.id===t),s=le(n,this.triageTargetSelection,this.runtimes);if(s.ctaMode==="disabled"){this.errorMessage=s.detail||s.summary;return}let a=this.ingestDocByEvent[e.event_id]?.pageId,l=Qi(e,{skillId:t,mode:this.harnessMode,...this.triageTargetSelection.harness?{harness:this.triageTargetSelection.harness}:{},...this.triageTargetSelection.model?{model:this.triageTargetSelection.model}:{},...this.triageTargetSelection.thinking?{thinking:this.triageTargetSelection.thinking}:{},...this.triageTargetSelection.runnerId?{runnerId:this.triageTargetSelection.runnerId}:{},...s.pinnedRunnerLabel?{runnerLabel:s.pinnedRunnerLabel}:{},...a?{linkedDocPageId:a}:{}}),d=await this.transport.captureEvent(l),p={helperEventId:d.event_id,...d.run_id?{runId:d.run_id}:{},mode:this.harnessMode,...this.triageTargetSelection.harness?{harness:this.triageTargetSelection.harness}:{},status:"queued",steps:[],suggestedCandidates:[]};this.harnessTriageByEvent={...this.harnessTriageByEvent,[e.event_id]:p},this.harnessPollStartedAt.set(e.event_id,Date.now()),this.startHarnessPolling(),this.pollHarnessStates(),this.dispatchEvent(new CustomEvent("escurel-run-triggered",{bubbles:!0,composed:!0,detail:{source:"inbox-triage",eventId:d.event_id,runId:d.run_id}}))}catch(n){this.errorMessage=n instanceof Error?n.message:String(n)}finally{this.harnessStartingFor=void 0}}stopHarnessPolling(){this.harnessPollTimer&&(clearInterval(this.harnessPollTimer),this.harnessPollTimer=void 0)}hasActiveHarnessTriage(){return Object.values(this.harnessTriageByEvent).some(e=>e.status==="queued"||e.status==="running")}startHarnessPolling(){if(this.pushActive){this.stopHarnessPolling();return}this.harnessPollTimer||!this.isConnectedLive||(this.harnessPollTimer=setInterval(()=>{if(this.pushActive){this.stopHarnessPolling();return}this.pollHarnessStates()},cd))}async pollHarnessStates(){if(!this.transport?.listEvents||!this.isConnectedLive)return;let e=Object.entries(this.harnessTriageByEvent).filter(([,l])=>l.status==="queued"||l.status==="running");if(!e.length){this.harnessPollTimer&&(clearInterval(this.harnessPollTimer),this.harnessPollTimer=void 0);return}let t=Date.now(),n={...this.harnessTriageByEvent},s=!1;for(let[l,d]of e){let p=this.harnessPollStartedAt.get(l)??t;if(!(t-p>Ks))try{let h=await this.transport.listEvents({root_event_id:d.helperEventId,include_system:!0,limit:50}),u=Gi(d.helperEventId,h.events??[],{mode:d.mode,...d.harness?{harness:d.harness}:{},...d.runId?{runId:d.runId}:{}});for(let f of u.suggestedCandidates)if(!f.pageId&&f.wikilink&&this.transport.resolve)try{let m=await this.transport.resolve(`[[${f.wikilink}]]`);m.exists&&m.page?.page_id&&(f.pageId=m.page.page_id,this.resolvedTitlesByPage={...this.resolvedTitlesByPage,[m.page.page_id]:{title:He(m.page.page_id,void 0,m.page.slug),skill:m.page.skill}})}catch{}n[l]=u,s=!0}catch{}}s&&(this.harnessTriageByEvent=n),!Object.values(n).some(l=>(l.status==="queued"||l.status==="running")&&t-(this.harnessPollStartedAt.get(l.helperEventId)??t)<=Ks)&&this.harnessPollTimer&&(clearInterval(this.harnessPollTimer),this.harnessPollTimer=void 0)}async copyTriagePrompt(e){let t=this.ingestDocByEvent[e.event_id]?.pageId,n=Yi(e,t);try{await navigator.clipboard.writeText(n)}catch{}this.copiedForEvent=e.event_id,this.copiedTimer&&clearTimeout(this.copiedTimer),this.copiedTimer=setTimeout(()=>{this.copiedForEvent===e.event_id&&(this.copiedForEvent=void 0)},2500)}emitOpenPage(e){if(this.inlinePreview&&this.transport?.expand){this.openInlinePreview(e);return}this.dispatchEvent(new CustomEvent("escurel-open-page",{detail:{pageId:e},bubbles:!0,composed:!0}))}async openInlinePreview(e){if(this.transport?.expand){this.previewOpen=!0,this.previewLoading=!0,this.previewError="",this.previewPage={pageId:e,title:this.resolveTargetLabel(e),skill:e.split("/")[2]||"record",body:""};try{let t=await this.transport.expand(e),n=t.frontmatter??{},s=He(e,n,t.page?.slug),a=t.page?.skill??(e.split("/")[2]||"record"),l=typeof n.summary=="string"&&n.summary.trim()?n.summary.trim():void 0,d=(t.body??"").replace(/^---\r?\n[\s\S]*?\r?\n---\r?\n?/,"").trim();this.previewPage={pageId:e,title:s,skill:a,...l?{summary:l}:{},body:d}}catch(t){this.previewError=t instanceof Error?t.message:String(t)}finally{this.previewLoading=!1}}}renderInlinePreview(){if(!this.previewOpen)return c;let e=this.previewPage,t=this.selectedEvent,n=!!(t&&!t.instance_page_id&&e?.pageId&&!this.previewLoading&&!this.previewError);return o`
      <div
        class="inline-preview-backdrop"
        role="dialog"
        aria-modal="true"
        aria-label=${e?.title||"Record preview"}
        @click=${s=>{s.target===s.currentTarget&&(this.previewOpen=!1)}}
      >
        <div class="inline-preview-card" data-inline-preview=${e?.pageId??""}>
          <div class="inline-preview-head">
            <div class="candidate-title-group">
              <span class="candidate-title">${e?.title||"Loading\u2026"}</span>
              ${e?.skill?o`<span class="skill-pill">${this.humanizeSkillLabel(e.skill)}</span>`:c}
            </div>
            <div class="candidate-actions">
              ${n?o`<button
                    type="button"
                    class="primary"
                    data-action="assign-inline-preview"
                    ?disabled=${this.assigningId===t.event_id}
                    @click=${()=>{let s=e.pageId,a=e.title;this.previewOpen=!1,this.assignTarget(t.event_id,s,a)}}
                  >
                    Assign
                  </button>`:c}
              <button
                type="button"
                data-action="close-inline-preview"
                @click=${()=>{this.previewOpen=!1}}
              >
                ← Back
              </button>
            </div>
          </div>
          <div class="inline-preview-body">
            ${this.previewLoading?o`<div class="loading-card">Loading record…</div>`:this.previewError?o`<div class="banner error">${this.previewError}</div>`:o`
                    ${e?.summary?o`<p class="event-body"><strong>${e.summary}</strong></p>`:c}
                    ${e?.body?o`<pre class="inline-preview-pre">${e.body.slice(0,4e3)}</pre>`:o`<p class="helper-note">No body text on this record.</p>`}
                    <span class="row-meta">${e?.pageId}</span>
                  `}
          </div>
        </div>
      </div>
    `}emitOpenRun(e){this.dispatchEvent(new CustomEvent("escurel-open-run",{detail:e,bubbles:!0,composed:!0}))}emitStartRunner(){this.dispatchEvent(new CustomEvent("escurel-start-runner",{bubbles:!0,composed:!0}))}diagTone(e){return e==="eligible"||e==="ready"||e==="processed"?"ok":e==="claimed"?"accent":e==="incomplete"||e==="unavailable"||e==="awaiting_assignment"||e==="queued"?"warn":e==="requirements_unmet"||e==="rejected"||e==="error"||e==="dead_letter"?"bad":"accent"}humanizeSkillLabel(e){return e.replace(/[_-]+/g," ").replace(/\b\w/g,t=>t.toUpperCase())}async triggerAssignedEvent(e,t){if(!this.transport?.captureEvent){this.errorMessage="This transport does not support triggering runs.";return}let n=(e.label_skill??"").trim();if(!n||n.startsWith("escurel:")){this.errorMessage="This event does not have a runnable skill.";return}let s=`${e.event_id}:${t}`;if(this.triggeringEventKey)return;let a=this.skills.find(d=>d.id===n),l=le(a,this.assignedTargetSelection,this.runtimes);if(l.ctaMode==="disabled"){this.errorMessage=l.detail||l.summary;return}this.triggeringEventKey=s,this.errorMessage="";try{let d=at({skill:n,...e.instance_page_id?{pageId:e.instance_page_id}:{},mode:t,...this.assignedTargetSelection.harness?{harness:this.assignedTargetSelection.harness}:{},...this.assignedTargetSelection.model?{model:this.assignedTargetSelection.model}:{},...this.assignedTargetSelection.thinking?{thinking:this.assignedTargetSelection.thinking}:{},...this.assignedTargetSelection.runnerId?{runnerId:this.assignedTargetSelection.runnerId}:{},...l.pinnedRunnerLabel?{runnerLabel:l.pinnedRunnerLabel}:{},title:e.title?.trim()||`${this.humanizeSkillLabel(n)}`,body:e.body?.trim()||`Triggered from inbox event ${e.event_id}.`,extraProvenance:{triggered_from_event_id:e.event_id}}),p=await this.transport.captureEvent(d);this.triggeredRunByEvent={...this.triggeredRunByEvent,[e.event_id]:{eventId:p.event_id,...p.run_id?{runId:p.run_id}:{},mode:t}},this.lastCaptured={eventId:p.event_id,...p.run_id?{runId:p.run_id}:{}},this.statusMessage=`${t==="plan"?"Plan":"Run"} queued (${p.event_id}).`,this.dispatchEvent(new CustomEvent("escurel-run-triggered",{bubbles:!0,composed:!0,detail:{source:"inbox-assigned",eventId:p.event_id,runId:p.run_id}})),this.statusOpenPageId=e.instance_page_id??void 0,this.emitCountsChanged(),await this.loadInbox(!1)}catch(d){this.errorMessage=d instanceof Error?d.message:String(d)}finally{this.triggeringEventKey=""}}humanizeStatus(e,t,n){let s=t?.state??"";return e.status==="processed"||s==="processed"?{label:"Processed",tone:"ok"}:s==="claimed"?{label:"Agent working",tone:"accent",hint:"Agent working on this now\u2026"}:s==="recovering"?{label:"Recovering",tone:"warn",hint:t?.reason||"Server recently restarted; waiting for the claim recovery window before picking up pre-restart events."}:s==="dead_letter"||s==="error"||s==="rejected"?{label:"Failed",tone:"bad",...t?.reason?{hint:t.reason}:{}}:!e.instance_page_id&&!e.run_id?n?.hasSuggestedCandidate?{label:"Match suggested",tone:"teal"}:{label:this.compactMobile?"Unsorted":"Needs assignment",tone:"warn"}:s==="eligible"||s==="ready"?{label:"Ready",tone:"ok"}:s==="incomplete"?{label:"Incomplete",tone:"warn",hint:"Waiting for an eligible runner."}:s==="requirements_unmet"||s==="unavailable"?{label:"Paused",tone:"warn",hint:this.compactMobile?"Paused \u2014 waiting for runner.":"Paused \u2014 start the local runner to process this item."}:{label:e.status==="inbox"?"Waiting":e.status,tone:this.diagTone(s||e.status)}}resolveTargetLabel(e){let t=this.resolvedTitlesByPage[e];return t?t.title:He(e)}async openWikilink(e){if(this.transport?.resolve)try{let n=(await this.transport.resolve(e))?.page?.page_id;if(n){this.emitOpenPage(n);return}}catch{}this.dispatchEvent(new CustomEvent("escurel-wikilink",{detail:e,bubbles:!0,composed:!0}))}renderHarnessCard(e){let t=this.harnessTriageByEvent[e.event_id];if(!t)return c;let n=t.status==="queued"||t.status==="running",s=t.status==="failed",a=s&&/not logged in|\/login/i.test(t.summary??"");return o`
      <section
        class=${`harness-card ${s?"failed":""}`}
        data-harness-triage=${e.event_id}
      >
        <div class="candidate-head">
          <span class="section-label">
            ${n?this.compactMobile?"Assistant working\u2026":"Harness triaging\u2026":s?"Harness triage failed":"Harness recommendation"}
          </span>
          <div class="candidate-actions">
            ${t.harness?o`<span class="skill-pill">${t.harness}</span>`:c}
            <button
              type="button"
              class="ghost"
              data-open-run=${t.runId??t.helperEventId}
              @click=${()=>this.emitOpenRun({eventId:t.helperEventId,...t.runId?{runId:t.runId}:{}})}
            >
              Open run →
            </button>
          </div>
        </div>
        ${s?o`
              ${t.summary?o`<p class="harness-error-msg">${t.summary}</p>`:c}
              ${a?o`<p class="helper-note">
                    Authenticate this harness CLI (for example, run <code>claude /login</code> in your terminal) or choose another harness below.
                  </p>`:c}
            `:t.summary?o`<div
                class="harness-summary markdown-body"
                @escurel-wikilink=${l=>void this.openWikilink(l.detail)}
              >
                ${ee(t.summary)}
              </div>`:c}
        ${t.steps.length?o`<ul class="harness-steps">
              ${t.steps.map(l=>o`<li>${l}</li>`)}
            </ul>`:n?o`<p class="helper-note">Searching your knowledge base and preparing suggestions…</p>`:c}
        ${t.suggestedCandidates.some(l=>l.pageId)?o`<div class="other-matches">
              ${t.suggestedCandidates.filter(l=>!!l.pageId).map(l=>o`
                    <div class="match-row">
                      <div class="match-row-main">
                        <div class="match-row-title">
                          <span class="match-row-name">${this.resolveTargetLabel(l.pageId)}</span>
                          <span class="skill-pill">${this.humanizeSkillLabel(l.pageId.split("/")[2]||"record")}</span>
                        </div>
                        ${l.rationale?o`<span class="match-row-snippet">${l.rationale}</span>`:c}
                      </div>
                      <div class="match-row-actions">
                        <button
                          type="button"
                          class="ghost"
                          @click=${()=>this.emitOpenPage(l.pageId)}
                        >
                          Preview
                        </button>
                        <button
                          type="button"
                          class="primary"
                          data-assign-harness-btn=${l.pageId}
                          ?disabled=${this.assigningId===e.event_id}
                          @click=${()=>void this.assignTarget(e.event_id,l.pageId)}
                        >
                          Assign
                        </button>
                      </div>
                    </div>
                  `)}
            </div>`:c}
      </section>
    `}renderAssignmentAssistant(e,t){let s=ot(this.runtimes).onlineCount>0,a=this.assistExpandedByEvent[e.event_id]??!t,l=this.spotlightQuery.trim(),d=l.startsWith("markdown/")||l.startsWith("instances/");if(!a)return o`
        <button
          type="button"
          class="assist-toggle"
          data-action="toggle-assist"
          @click=${()=>{this.assistExpandedByEvent={...this.assistExpandedByEvent,[e.event_id]:!0}}}
        >
          ${this.compactMobile?"Find another note, ask the assistant, or create new":"Find another record, ask a harness, or create new"}
        </button>
      `;let h=(this.writableSkills.find(u=>u.id===this.createSkillId)?.fields??[]).filter(u=>u.required&&u.name!=="title"&&u.name!=="name"&&u.name!=="at");return o`
      <section class="assist-box" data-assist-panel=${e.event_id}>
        ${t?o`<div class="candidate-head">
              <span class="section-label">Assignment assistant</span>
              <button
                type="button"
                class="ghost"
                @click=${()=>{this.assistExpandedByEvent={...this.assistExpandedByEvent,[e.event_id]:!1}}}
              >
                Hide
              </button>
            </div>`:o`<p class="empty-match-lead">
              ${this.compactMobile?o`<strong>No matching note yet</strong> — search your notes, ask an assistant, or create a new note.`:o`<strong>No strong match found yet</strong> — search your knowledge base, ask an agent harness, or create a new record.`}
            </p>`}

        <div class="segmented" role="group" aria-label="Assignment options">
          <button
            type="button"
            class="seg-btn"
            data-assist-mode="search"
            aria-pressed=${this.assistMode==="search"?"true":"false"}
            @click=${()=>{this.assistMode="search"}}
          >
            Search
          </button>
          <button
            type="button"
            class="seg-btn"
            data-assist-mode="harness"
            aria-pressed=${this.assistMode==="harness"?"true":"false"}
            @click=${()=>{this.assistMode="harness"}}
          >
            ${this.compactMobile?"Ask assistant":"Ask Harness"}
          </button>
          <button
            type="button"
            class="seg-btn"
            data-assist-mode="create"
            aria-pressed=${this.assistMode==="create"?"true":"false"}
            @click=${()=>{this.assistMode="create",this.syncCreateFormForEvent(e)}}
          >
            ${this.compactMobile?"New note":"Create New"}
          </button>
        </div>

        ${this.assistMode==="search"?o`
              <input
                type="text"
                class="spotlight-input"
                aria-label=${this.compactMobile?"Search notes":"Search records semantically or by keyword"}
                data-spotlight-search=${e.event_id}
                placeholder=${this.compactMobile?"Search notes\u2026":"Search records semantically or by keyword\u2026"}
                .value=${this.spotlightQuery}
                @input=${u=>{this.spotlightQuery=u.target.value,this.scheduleSpotlightSearch()}}
              />
              ${this.userSkills.length?o`<div class="pill-row" role="group" aria-label="Filter search by skill">
                    <button
                      type="button"
                      class="filter-chip"
                      aria-pressed=${this.spotlightSkill===""?"true":"false"}
                      @click=${()=>{this.spotlightSkill="",this.spotlightTouched=!!this.spotlightQuery.trim(),this.runSpotlightSearch()}}
                    >
                      All
                    </button>
                    ${this.userSkills.slice(0,8).map(u=>o`
                        <button
                          type="button"
                          class="filter-chip"
                          data-skill-filter=${u.id}
                          aria-pressed=${this.spotlightSkill===u.id?"true":"false"}
                          @click=${()=>{this.spotlightSkill=u.id,this.spotlightTouched=!0,this.runSpotlightSearch()}}
                        >
                          ${u.title||this.humanizeSkillLabel(u.id)}
                        </button>
                      `)}
                  </div>`:c}
              ${this.spotlightLoading?o`<div class="loading-card">Searching records…</div>`:this.spotlightResults.length||d?o`<div class="other-matches">
                      ${d?o`
                            <div class="match-row">
                              <div class="match-row-main">
                                <div class="match-row-title">
                                  <span class="match-row-name">${l}</span>
                                  <span class="skill-pill">Direct path</span>
                                </div>
                              </div>
                              <div class="match-row-actions">
                                <button
                                  type="button"
                                  class="primary"
                                  data-assign-direct-btn=${e.event_id}
                                  ?disabled=${this.assigningId===e.event_id}
                                  @click=${()=>void this.assignTarget(e.event_id,l)}
                                >
                                  Assign
                                </button>
                              </div>
                            </div>
                          `:c}
                      ${this.spotlightResults.map(u=>o`
                          <div class="match-row" data-search-hit=${u.pageId}>
                            <div class="match-row-main">
                              <div class="match-row-title">
                                <span class="match-row-name" title=${u.title}>${u.title}</span>
                                <span class="skill-pill">${this.humanizeSkillLabel(u.skill)}</span>
                              </div>
                              ${u.snippet?o`<span class="match-row-snippet">${u.snippet}</span>`:c}
                            </div>
                            <div class="match-row-actions">
                              <button
                                type="button"
                                class="ghost"
                                @click=${()=>this.emitOpenPage(u.pageId)}
                              >
                                Preview
                              </button>
                              <button
                                type="button"
                                data-assign-search-btn=${u.pageId}
                                ?disabled=${this.assigningId===e.event_id}
                                @click=${()=>void this.assignTarget(e.event_id,u.pageId,u.title)}
                              >
                                Assign
                              </button>
                            </div>
                          </div>
                        `)}
                    </div>`:this.spotlightTouched?o`<p class="helper-note">${this.compactMobile?"No matching notes found. Try another term, pick a skill above, or switch to New note.":"No matching records found. Try another term, pick a skill above, or switch to Create New."}</p>`:o`<p class="helper-note">Type a topic or click a skill pill to browse existing records.</p>`}
            `:c}

        ${this.assistMode==="harness"?(()=>{let u=this.skills.find(x=>x.id===e.label_skill&&!Dt(x.id))?.id||this.userSkills[0]?.id||e.label_skill,f=this.skills.find(x=>x.id===u),m=le(f,this.triageTargetSelection,this.runtimes);return o`
                <p class="helper-note">
                  ${this.compactMobile?"Ask the assistant to search your notes and suggest the best match.":"Ask a runner harness to search your knowledge base and suggest or assign the best record."}
                </p>
                <div class="segmented" role="group" aria-label="Triage mode">
                  <button
                    type="button"
                    class="seg-btn"
                    data-triage-mode="plan"
                    aria-pressed=${this.harnessMode==="plan"?"true":"false"}
                    @click=${()=>{this.harnessMode="plan"}}
                  >
                    Suggest first
                  </button>
                  <button
                    type="button"
                    class="seg-btn"
                    data-triage-mode="run"
                    aria-pressed=${this.harnessMode==="run"?"true":"false"}
                    @click=${()=>{this.harnessMode="run"}}
                  >
                    Auto-assign
                  </button>
                </div>
                <escurel-run-target
                  .skill=${f}
                  .runtimes=${this.runtimes}
                  .selection=${this.triageTargetSelection}
                  .hideStartRunner=${this.compactMobile}
                  @escurel-target-change=${x=>{this.triageTargetSelection=x.detail.selection}}
                ></escurel-run-target>
                <div class="drawer-actions">
                  <button
                    type="button"
                    class=${m.ctaMode==="queue"?"":"primary"}
                    data-ask-harness-btn=${e.event_id}
                    ?disabled=${this.harnessStartingFor===e.event_id||m.ctaMode==="disabled"}
                    @click=${()=>void this.askHarnessToTriage(e)}
                  >
                    ${this.harnessStartingFor===e.event_id?o`<span class="escurel-spinner" aria-hidden="true"></span>Starting…`:m.ctaMode==="queue"?this.compactMobile?"Queue task":"Queue Triage":this.compactMobile?"Ask assistant":"Ask Harness"}
                  </button>
                  <button
                    type="button"
                    data-copy-prompt-btn=${e.event_id}
                    @click=${()=>void this.copyTriagePrompt(e)}
                  >
                    ${this.copiedForEvent===e.event_id?"Copied":"Copy Prompt"}
                  </button>
                </div>
              `})():c}

        ${this.assistMode==="create"?this.writableSkills.length?o`
                <div class="create-grid">
                  <div class="field">
                    <label for="create-skill">Skill</label>
                    <select
                      id="create-skill"
                      .value=${this.createSkillId}
                      @change=${u=>{this.onCreateSkillChange(u.target.value)}}
                    >
                      ${this.writableSkills.map(u=>o`<option value=${u.id}>${u.title||this.humanizeSkillLabel(u.id)}</option>`)}
                    </select>
                  </div>
                  <div class="field">
                    <label for="create-title">Title</label>
                    <input
                      id="create-title"
                      type="text"
                      data-create-title=${e.event_id}
                      .value=${this.createTitle}
                      @input=${u=>{this.createTitle=u.target.value}}
                    />
                  </div>
                  ${h.map(u=>u.kind==="enum"&&u.values?.length?o`
                          <div class="field">
                            <label for=${`create-field-${u.name}`}>${u.label||this.humanizeSkillLabel(u.name)}</label>
                            <select
                              id=${`create-field-${u.name}`}
                              .value=${this.createFields[u.name]??u.values[0]}
                              @change=${f=>{this.createFields={...this.createFields,[u.name]:f.target.value}}}
                            >
                              ${u.values.map(f=>o`<option value=${f}>${f}</option>`)}
                            </select>
                          </div>
                        `:o`
                          <div class="field">
                            <label for=${`create-field-${u.name}`}>${u.label||this.humanizeSkillLabel(u.name)}</label>
                            <input
                              id=${`create-field-${u.name}`}
                              type="text"
                              .value=${this.createFields[u.name]??""}
                              @input=${f=>{this.createFields={...this.createFields,[u.name]:f.target.value}}}
                            />
                          </div>
                        `)}
                  <div class="field full-row">
                    <label for="create-notes">Notes (optional)</label>
                    <textarea
                      id="create-notes"
                      .value=${this.createNotes}
                      @input=${u=>{this.createNotes=u.target.value}}
                    ></textarea>
                  </div>
                </div>
                <div class="drawer-actions">
                  <button
                    type="button"
                    class="primary"
                    data-create-assign-btn=${e.event_id}
                    ?disabled=${this.creating||this.assigningId===e.event_id}
                    @click=${()=>void this.createAndAssign(e)}
                  >
                    ${this.creating?o`<span class="escurel-spinner" aria-hidden="true"></span>Creating…`:"Create & Assign"}
                  </button>
                </div>
              `:o`<p class="helper-note">No writable markdown skills are available in this knowledge base.</p>`:c}
      </section>
    `}renderDetailPane(e,t){let n=this.diagnostics?.events?.[e.event_id],s=this.candidatesByEvent[e.event_id],a=!!this.candidatesLoadingByEvent[e.event_id],l=!!(!e.instance_page_id&&s?.some(y=>y.confidence==="high"||y.confidence==="medium")),d=this.humanizeStatus(e,n,{hasSuggestedCandidate:l}),p=gi(e)||st(e,420),h=this.ingestDocByEvent[e.event_id],u=s?.[0],f=s?.slice(1)??[],m=t??this.groupedCaptures.find(y=>y.eventIds.includes(e.event_id)),x=m?.count??1,k=!!(m&&x>1);return o`
      <div class="detail-inner" data-detail-event-id=${e.event_id}>
        <div class="detail-header">
          <div class="detail-title-row">
            <h2 class="detail-title">${e.title||e.event_id}</h2>
            <div class="detail-header-actions">
              <span class=${`badge ${d.tone}`} data-diag-state=${n?.state??""}>
                <span class="event-status-dot" aria-hidden="true"></span>${d.label}
              </span>
              ${this.canDismiss&&this.transport?.dismissEvent&&e.status==="inbox"?o`<button
                    type="button"
                    class="btn-delete"
                    data-action="dismiss-event"
                    data-dismiss-event=${e.event_id}
                    ?disabled=${this.dismissingId===e.event_id}
                    @click=${()=>{this.confirmDismissId=this.confirmDismissId===e.event_id?void 0:e.event_id}}
                  >
                    Dismiss
                  </button>`:c}
            </div>
          </div>
          ${this.confirmDismissId===e.event_id?Te(k?{message:`Dismiss all ${x} events in "${e.title||e.event_id}" from Inbox?`,button:`Dismiss ${x} events`,detail:`Removes all ${x} messages in this conversation from your Inbox without assigning them to a record.`}:{message:`Dismiss "${e.title||e.event_id}" from Inbox?`,button:"Dismiss",detail:"Removes this item from your Inbox without assigning it to a record."},()=>void this.dismissInboxEvent(e),()=>{this.confirmDismissId=void 0},{busy:this.dismissingId===e.event_id,busyLabel:"Dismissing\u2026"}):c}
          <div class="event-meta">
            <span>${this.humanizeSkillLabel(e.label_skill)}</span>
            ${e.source?o`<span>· ${this.humanizeSkillLabel(e.source)}</span>`:c}
            ${e.at?o`<span title=${de(e.at)}>· ${Pe(e.at)}</span>`:c}
          </div>
        </div>

        ${k&&m?o`
              <div class="conversation-group-panel" data-conversation-group=${x}>
                <div class="conversation-group-head">
                  <span class="group-count-badge">${x} messages in conversation</span>
                </div>
                <ul class="conversation-peer-list">
                  ${m.events.map(y=>o`
                      <li class="conversation-peer-item">
                        <span class="conversation-peer-title" title=${y.title||y.event_id}>
                          ${y.title||y.event_id}
                        </span>
                        ${y.at?o`<span class="conversation-peer-time" title=${de(y.at)}>
                              ${Pe(y.at)}
                            </span>`:c}
                      </li>
                    `)}
                </ul>
              </div>
            `:c}

        ${p||h&&u?.pageId!==h.pageId?o`
              <div class="preview-block">
                ${p?o`<p class="event-body">${p}</p>`:c}
                ${h&&u?.pageId!==h.pageId?o`<div class="linked-doc-row">
                      <span>Uploaded file: <strong>${h.title}</strong></span>
                      <button
                        type="button"
                        class="link"
                        @click=${()=>this.emitOpenPage(h.pageId)}
                      >
                        Open
                      </button>
                    </div>`:c}
              </div>
            `:c}

        ${d.hint?o`<div class="diag-line">${d.hint}</div>`:c}

        ${e.instance_page_id?(()=>{let y=this.humanizeSkillLabel(e.label_skill||"Skill"),b=this.skills.find(G=>G.id===e.label_skill),_=le(b,this.assignedTargetSelection,this.runtimes),E=!!this.transport?.captureEvent&&e.status!=="processed"&&!e.run_id&&!!e.label_skill&&!e.label_skill.startsWith("escurel:"),I=this.triggeredRunByEvent[e.event_id],C=this.triggeringEventKey===`${e.event_id}:run`,A=this.triggeringEventKey===`${e.event_id}:plan`,D=!!this.triggeringEventKey||_.ctaMode==="disabled";return o`
                <section class="assigned-card">
                  <div class="assigned-head">
                    <div class="assigned-info">
                      <span class="section-label">Assigned record</span>
                      <span class="assigned-title">${this.resolveTargetLabel(e.instance_page_id)}</span>
                    </div>
                    <div class="candidate-actions">
                      <button
                        type="button"
                        class=${E?"":"primary"}
                        data-open-page=${e.instance_page_id}
                        @click=${()=>this.emitOpenPage(e.instance_page_id)}
                      >
                        Open record
                      </button>
                      ${e.run_id?o`<button
                            type="button"
                            data-open-run=${e.run_id}
                            @click=${()=>this.emitOpenRun({runId:e.run_id,eventId:e.event_id,skill:e.label_skill,pageId:e.instance_page_id})}
                          >
                            View run →
                          </button>`:I?o`<button
                              type="button"
                              data-open-run=${I.runId??I.eventId}
                              @click=${()=>this.emitOpenRun({...I.runId?{runId:I.runId}:{},eventId:I.eventId,skill:e.label_skill,pageId:e.instance_page_id})}
                            >
                              View run →
                            </button>`:c}
                    </div>
                  </div>
                  ${E?o`<div class="assigned-run-row">
                        <escurel-run-target
                          compact
                          .skill=${b}
                          .runtimes=${this.runtimes}
                          .selection=${this.assignedTargetSelection}
                          .hideStartRunner=${this.compactMobile}
                          @escurel-target-change=${G=>{this.assignedTargetSelection=G.detail.selection}}
                        ></escurel-run-target>
                        <div class="assigned-run-actions">
                          <button
                            type="button"
                            data-plan-assigned=${e.event_id}
                            ?disabled=${D}
                            @click=${()=>void this.triggerAssignedEvent(e,"plan")}
                          >
                            ${A?o`<span class="escurel-spinner" aria-hidden="true"></span>Planning…`:"Plan"}
                          </button>
                          <button
                            type="button"
                            class=${_.ctaMode==="queue"?"":"primary"}
                            data-run-assigned=${e.event_id}
                            ?disabled=${D}
                            @click=${()=>void this.triggerAssignedEvent(e,"run")}
                          >
                            ${C?o`<span class="escurel-spinner" aria-hidden="true"></span>Starting…`:_.ctaMode==="queue"?`Queue ${y}`:`Run ${y}`}
                          </button>
                        </div>
                      </div>`:c}
                </section>
              `})():o`
              ${a&&!s?o`<div class="loading-card">Searching your knowledge base for matching records…</div>`:u?o`
                      <section class="candidate-primary" data-top-candidate=${u.pageId}>
                        <div class="candidate-head">
                          <span class="section-label">Suggested match</span>
                          <span class="badge teal">${u.reason}</span>
                        </div>
                        <div class="candidate-title-group">
                          <span class="candidate-title">${u.title}</span>
                          <span class="skill-pill">${this.humanizeSkillLabel(u.skill)}</span>
                        </div>
                        ${u.snippet?o`<p class="candidate-snippet">${u.snippet}</p>`:c}
                        <div class="candidate-actions">
                          <button
                            type="button"
                            class="primary"
                            data-assign-candidate-btn=${u.pageId}
                            ?disabled=${this.assigningId===e.event_id}
                            @click=${()=>void this.assignTarget(e.event_id,u.pageId,u.title)}
                          >
                            ${this.assigningId===e.event_id?o`<span class="escurel-spinner" aria-hidden="true"></span>Assigning…`:`Assign to "${u.title}"`}
                          </button>
                          <button
                            type="button"
                            @click=${()=>this.emitOpenPage(u.pageId)}
                          >
                            Preview
                          </button>
                        </div>
                      </section>
                      ${f.length?o`
                            <span class="section-label">Other close matches</span>
                            <div class="other-matches">
                              ${f.map(y=>o`
                                  <div class="match-row" data-candidate-row=${y.pageId}>
                                    <div class="match-row-main">
                                      <div class="match-row-title">
                                        <span class="match-row-name" title=${y.title}>${y.title}</span>
                                        <span class="skill-pill">${this.humanizeSkillLabel(y.skill)}</span>
                                      </div>
                                      ${y.snippet?o`<span class="match-row-snippet">${y.snippet}</span>`:o`<span class="match-row-snippet">${y.reason}</span>`}
                                    </div>
                                    <div class="match-row-actions">
                                      <button
                                        type="button"
                                        class="ghost"
                                        @click=${()=>this.emitOpenPage(y.pageId)}
                                      >
                                        Preview
                                      </button>
                                      <button
                                        type="button"
                                        data-assign-candidate-btn=${y.pageId}
                                        ?disabled=${this.assigningId===e.event_id}
                                        @click=${()=>void this.assignTarget(e.event_id,y.pageId,y.title)}
                                      >
                                        Assign
                                      </button>
                                    </div>
                                  </div>
                                `)}
                            </div>
                          `:c}
                    `:c}

              ${this.renderHarnessCard(e)}
              ${!a||s?this.renderAssignmentAssistant(e,!!u):c}
            `}

        <details class="event-details">
          <summary>Technical details</summary>
          <div class="details-grid">
            <span>Event ID: ${e.event_id}</span>
            ${e.instance_page_id?o`<span>Target path: ${e.instance_page_id}</span>`:c}
            ${n?.reason?o`<span>Diagnostic: ${n.reason}</span>`:c}
            ${fi(e)?o`<details class="event-raw">
                  <summary>Raw event data</summary>
                  <pre>${Pt(e.body??void 0)}</pre>
                </details>`:c}
          </div>
        </details>
      </div>
    `}renderLogEventCard(e){let t=gi(e),n=this.humanizeStatus(e,void 0);return o`
      <article class="event-card" data-event-id=${e.event_id}>
        <div class="event-top">
          <span class="event-title">${e.title||e.event_id}</span>
          <span class=${`badge ${n.tone}`}>
            <span class="event-status-dot" aria-hidden="true"></span>${n.label}
          </span>
        </div>
        <div class="event-meta">
          <span>${this.humanizeSkillLabel(e.label_skill)}</span>
          ${e.source?o`<span>· ${this.humanizeSkillLabel(e.source)}</span>`:c}
          ${e.at?o`<span>· ${de(e.at)}</span>`:c}
          ${e.instance_page_id?o`<span>· ${this.resolveTargetLabel(e.instance_page_id)}</span>`:o`<span>· Unassigned</span>`}
        </div>
        ${t?o`<p class="event-body">${t}</p>`:c}
        <div class="event-actions">
          ${e.instance_page_id?o`<button
                type="button"
                data-open-page=${e.instance_page_id}
                @click=${()=>this.emitOpenPage(e.instance_page_id)}
              >
                Open record
              </button>`:c}
          ${e.run_id?o`<button
                type="button"
                data-open-run=${e.run_id}
                @click=${()=>this.emitOpenRun({runId:e.run_id,eventId:e.event_id,skill:e.label_skill,...e.instance_page_id?{pageId:e.instance_page_id}:{}})}
              >
                View run →
              </button>`:c}
        </div>
        <details class="event-details">
          <summary>Details</summary>
          <div class="details-grid">
            <span>Event ID: ${e.event_id}</span>
            ${e.instance_page_id?o`<span>Target path: ${e.instance_page_id}</span>`:c}
            ${fi(e)?o`<details class="event-raw">
                  <summary>Raw event data</summary>
                  <pre>${Pt(e.body??void 0)}</pre>
                </details>`:c}
          </div>
        </details>
      </article>
    `}renderOutboxBanner(){let e=this.outboxItems??[];if(!e.length)return c;let t=e.find(f=>f.delivery_state==="needs_attention"),n=!!t,s=t??e[0],a=e.slice(0,2).map(f=>f.title||f.event_id).join(", "),l=e.length>2?` +${e.length-2} more`:"",d=s?.error||e.find(f=>f.error)?.error,p=s?.delivery_label||"Saved on this phone",h=s?.action_label||"Retry",u=n?"needs_attention":s?.delivery_state||"saved_local";return o`
      <div
        class="outbox-banner ${n?"needs-attention":""}"
        data-outbox-banner
        data-delivery-state=${u}
        role="status"
      >
        <span class="outbox-banner-text">
          <strong>${p} (${e.length}):</strong>
          <span>${a}${l}</span>
          ${d?o`<span class="muted">(${d})</span>`:c}
        </span>
        <button
          type="button"
          data-action="retry-outbox"
          @click=${()=>this.dispatchEvent(new CustomEvent("escurel-outbox-flush",{bubbles:!0,composed:!0}))}
        >
          ${h}
        </button>
      </div>
    `}renderUndoBar(){if(!this.heldDecisions.length)return c;let e=this.heldDecisions.find(s=>s.id===this.lastHeldId)??this.heldDecisions[this.heldDecisions.length-1],t=e.item.action==="approve"?"Approved":"Rejected",n=this.heldDecisions.length>1?` (+${this.heldDecisions.length-1} more queued)`:"";return o`
      <div class="undo-bar" data-undo-bar role="status">
        <span>${t} "${e.item.title}"${n} — committing shortly</span>
        <button type="button" data-action="undo-decision" @click=${()=>this.undoLastDecision()}>
          ${this.compactMobile?"Undo":"Undo (Z)"}
        </button>
      </div>
    `}renderStackMode(){let e=this.currentStackDraft,t=this.stackQueueIds.filter(d=>this.visibleDrafts.some(p=>p.draft_id===d)).length,n=Math.max(this.stackTotal,t),s=Math.max(0,n-t),a=e?s+1:n,l=n>0?Math.min(100,Math.round(s/n*100)):100;return o`
      <div class="stack-shell" data-stack-mode>
        <div class="stack-header">
          <div>
            <strong>${this.compactMobile?"Review queue":"Review stack"}</strong>
            <span class="muted"> · ${e?`${a} of ${n}`:`${n} of ${n} complete`}</span>
          </div>
          <button
            type="button"
            data-action="exit-stack"
            @click=${()=>{this.stackMode=!1}}
          >
            Exit stack
          </button>
        </div>
        <div class="stack-progress-track" role="progressbar" aria-valuenow=${l} aria-valuemin="0" aria-valuemax="100">
          <div class="stack-progress-fill" style=${`width:${l}%`}></div>
        </div>
        ${this.renderUndoBar()}
        ${e?o`
              <escurel-draft-review
                .draft=${e}
                .diff=${this.draftDiffsById[e.draft_id]}
                .diffError=${this.draftDiffErrorsById[e.draft_id]??""}
                @draft-approve=${d=>this.decideDraftInStack(d.detail.draft,"approve",d.detail.editedContent)}
                @draft-discard=${d=>this.decideDraftInStack(d.detail.draft,"discard")}
              ></escurel-draft-review>
              <div class="stack-actions">
                <span class="stack-shortcuts">
                  Shortcuts: <kbd>A</kbd> Approve · <kbd>R</kbd> Reject · <kbd>S</kbd> Skip · <kbd>Z</kbd> Undo
                </span>
                <div class="candidate-actions">
                  <button
                    type="button"
                    data-action="stack-skip"
                    @click=${()=>this.skipCurrentStackDraft()}
                  >
                    Skip (S)
                  </button>
                </div>
              </div>
            `:o`
              <div class="stack-complete" data-stack-complete>
                <strong>All caught up</strong>
                <span class="muted">
                  ${this.stackSkippedIds.length?`${this.stackSkippedIds.length} draft${this.stackSkippedIds.length===1?"":"s"} skipped for later.`:"Every draft in this stack has been decided."}
                </span>
                <div class="candidate-actions">
                  ${this.stackSkippedIds.length?o`<button
                        type="button"
                        @click=${()=>{this.stackQueueIds=[...this.stackSkippedIds],this.stackSkippedIds=[]}}
                      >
                        Review skipped (${this.stackSkippedIds.length})
                      </button>`:c}
                  <button
                    type="button"
                    class="primary"
                    @click=${()=>{this.stackMode=!1}}
                  >
                    Back to Inbox
                  </button>
                </div>
              </div>
            `}
      </div>
    `}renderInboxView(){if(this.stackMode)return this.renderStackMode();let e=this.visibleDrafts,t=this.groupedCaptures,n=t.filter(C=>C.events.some(A=>!A.instance_page_id)).length,s=t.length-n,a=e.length+n,l=s>0?`All (${a} open \xB7 ${s} assigned)`:`All (${a})`,p=!(this.compactMobile&&this.errorMessage)?o`
          <div class="inbox-top-bar">
            <div class="inbox-filter-pills" role="group" aria-label="Filter inbox category">
              <button
                type="button"
                class="filter-chip"
                data-inbox-filter="all"
                aria-pressed=${this.inboxFilter==="all"?"true":"false"}
                @click=${()=>this.setInboxFilter("all")}
              >
                ${l}
              </button>
              <button
                type="button"
                class="filter-chip"
                data-inbox-filter="approvals"
                aria-pressed=${this.inboxFilter==="approvals"?"true":"false"}
                @click=${()=>this.setInboxFilter("approvals")}
              >
                Approvals (${e.length})
              </button>
              <button
                type="button"
                class="filter-chip"
                data-inbox-filter="captures"
                aria-pressed=${this.inboxFilter==="captures"?"true":"false"}
                @click=${()=>this.setInboxFilter("captures")}
              >
                ${this.compactMobile?`Incoming (${t.length})`:`Captures (${t.length})`}
              </button>
            </div>
            ${e.length>0&&!this.compactMobile?o`<button
                  type="button"
                  class="stack-launch-btn"
                  data-action="review-stack"
                  @click=${()=>this.startReviewStack()}
                >
                  Review stack (${e.length})
                </button>`:c}
          </div>
        `:c,h=this.inboxFilter!=="captures",u=this.inboxFilter!=="approvals",f=h?e:[],m=u?this.filteredGroups:[];if(!f.length&&!m.length&&!t.length&&!e.length)return this.errorMessage?o`
          ${p}
          ${this.renderOutboxBanner()}
          ${this.renderUndoBar()}
        `:o`
        ${p}
        ${this.renderOutboxBanner()}
        ${this.renderUndoBar()}
        ${this.loading?o`<div style="padding: 8px 14px;">
              <escurel-loading-state
                variant="list"
                label="Loading inbox…"
                .rows=${3}
                .active=${!0}
                @escurel-retry=${()=>void this.refresh()}
              ></escurel-loading-state>
            </div>`:o`<div class="empty-state empty-state-margin" role="status">
              Inbox is clear. Capture an event to trigger a run.
            </div>`}
      `;let x=u&&n>0&&s>0,k=h?this.selectedDraft:void 0,y=!k&&u?this.selectedGroup:void 0,b=y?.events[0],_=this.compactMobile&&this.mobileDetailOpen,E=this.compactMobile&&this.mobileDetailOpen,I=c;return o`
      ${_?c:p}
      ${this.renderOutboxBanner()}
      ${this.renderUndoBar()}
      <div class=${E?"triage-split mobile-detail-open":"triage-split"}>
        <aside class="queue-pane" aria-label="Inbox queue">
          ${x?o`
                <div class="queue-filters" role="group" aria-label="Filter inbox items">
                  <button
                    type="button"
                    class="filter-chip"
                    data-queue-filter="all"
                    aria-pressed=${this.queueFilter==="all"?"true":"false"}
                    @click=${()=>this.setQueueFilter("all")}
                  >
                    All (${t.length})
                  </button>
                  <button
                    type="button"
                    class="filter-chip"
                    data-queue-filter="unassigned"
                    aria-pressed=${this.queueFilter==="unassigned"?"true":"false"}
                    @click=${()=>this.setQueueFilter("unassigned")}
                  >
                    ${this.compactMobile?`Unsorted (${n})`:`Needs assignment (${n})`}
                  </button>
                  <button
                    type="button"
                    class="filter-chip"
                    data-queue-filter="assigned"
                    aria-pressed=${this.queueFilter==="assigned"?"true":"false"}
                    @click=${()=>this.setQueueFilter("assigned")}
                  >
                    Assigned (${s})
                  </button>
                </div>
              `:c}
          <div class="queue-list" @keydown=${this.onQueueKey}>
            ${f.map(C=>{let A=ze(C,this.draftDiffsById[C.draft_id]),H=k?.draft_id===C.draft_id;return o`
                <button
                  type="button"
                  class="inbox-row draft-queue-row"
                  data-draft-id=${C.draft_id}
                  aria-current=${H?"true":"false"}
                  @click=${()=>this.selectDraft(C.draft_id)}
                >
                  <div class="row-top">
                    <span class="row-title" title=${A.headline}>${A.headline}</span>
                    ${C.created_at?o`<span class="row-date" title=${de(C.created_at)}>${Pe(C.created_at)}</span>`:c}
                  </div>
                  <div class="row-bottom">
                    <span class="row-meta">${A.skillLabel}</span>
                    <span class="draft-row-tag">${A.isNewPage?"New draft":"Approval"}</span>
                  </div>
                </button>
              `})}
            ${m.map(C=>{let A=C.events[0],H=this.diagnostics?.events?.[A.event_id],D=this.candidatesByEvent[A.event_id],G=!!(!A.instance_page_id&&D?.some(se=>se.confidence==="high"||se.confidence==="medium")),W=this.humanizeStatus(A,H,{hasSuggestedCandidate:G}),X=W.label==="Match suggested"?"Suggested":W.label,re=!k&&b?.event_id===A.event_id;return o`
                <button
                  type="button"
                  class="inbox-row"
                  data-event-id=${A.event_id}
                  data-diag-state=${H?.state??""}
                  aria-current=${re?"true":"false"}
                  @click=${()=>this.selectEvent(A.event_id)}
                >
                  <div class="row-top">
                    <span class="row-title" title=${C.representativeTitle}>
                      ${C.representativeTitle}
                    </span>
                    ${C.count>1?o`<span class="group-count-badge" data-group-count=${C.count}>${C.count}</span>`:c}
                    ${C.latestTimestamp?o`<span class="row-date" title=${de(C.latestTimestamp)}>${Pe(C.latestTimestamp)}</span>`:c}
                  </div>
                  <div class="row-bottom">
                    <span class="row-meta">
                      ${this.humanizeSkillLabel(A.label_skill)}${A.source?` \xB7 ${this.humanizeSkillLabel(A.source)}`:""}
                    </span>
                    <span class=${`row-state ${W.tone}`}>
                      <span class="event-status-dot" aria-hidden="true"></span>${X}
                    </span>
                  </div>
                </button>
              `})}
            ${u&&this.inbox.hasMore?o`<button
                  type="button"
                  class="queue-more"
                  @click=${()=>void this.guard(()=>this.loadInbox(!0))}
                >
                  Load more
                </button>`:c}
          </div>
        </aside>
        <section class="detail-pane" aria-label="Selected inbox item">
          ${I}
          ${k?o`<div class="detail-inner">
                <escurel-draft-review
                  .draft=${k}
                  .diff=${this.draftDiffsById[k.draft_id]}
                  .diffError=${this.draftDiffErrorsById[k.draft_id]??""}
                  .compactMobile=${this.compactMobile}
                  @draft-approve=${C=>this.decideDraftWithUndo(C.detail.draft,"approve",C.detail.editedContent)}
                  @draft-discard=${C=>this.decideDraftWithUndo(C.detail.draft,"discard")}
                ></escurel-draft-review>
              </div>`:b?this.renderDetailPane(b,y):this.inboxFilter==="approvals"?o`<div class="empty-state">No pending approvals.</div>`:this.inboxFilter==="captures"?o`<div class="empty-state">No captures match this filter.</div>`:o`<div class="empty-state">Select an inbox item to triage it.</div>`}
        </section>
      </div>
    `}render(){let t=ot(this.runtimes).onlineCount>0,n=mt(this.visibleInboxEvents.filter(p=>!p.instance_page_id)).length,s=this.visibleDrafts.length+n,a=o`
      ${t||this.compactMobile?c:o`<button
            type="button"
            class="runner-offline-btn"
            data-action="start-runner"
            @click=${()=>this.emitStartRunner()}
          >
            Runner offline · Start
          </button>`}
      ${this.compactMobile?c:o`<button
            type="button"
            data-action="quick-capture"
            @click=${()=>this.dispatchEvent(new CustomEvent("escurel-quick-capture",{bubbles:!0,composed:!0}))}
          >
            + Capture
          </button>`}
      <button
        type="button"
        class=${this.compactMobile?"secondary":"primary"}
        data-action="toggle-capture"
        @click=${()=>{this.triggerOpen=!0}}
      >
        ${this.compactMobile?"Start task":"+ Run Skill"}
      </button>
      ${this.hideHeader?c:o`<button type="button" @click=${()=>void this.refresh()}>Refresh</button>`}
    `,l=!!(this.loading||this.assigningId||this.dismissingId||this.creating||this.harnessStartingFor||this.triggeringEventKey),d=this.dismissingId?"Dismissing inbox item\u2026":this.assigningId?"Assigning inbox item\u2026":this.creating?"Creating record\u2026":this.harnessStartingFor?"Starting harness\u2026":this.triggeringEventKey?"Starting skill run\u2026":"Loading inbox\u2026";return o`
      ${l?o`<div class="escurel-progress-bar" role="progressbar" aria-label=${d}></div>`:c}
      ${this.hideHeader?c:o`<header class="panel-header">
            <span class="title">Inbox &amp; Events</span>
            ${a}
          </header>`}

      ${this.compactMobile&&this.mobileDetailOpen?c:o`<nav class="tabs" role="tablist" aria-label=${this.compactMobile?"Inbox and History tabs":"Inbox and Event Log tabs"} @keydown=${this.onTabKey}>
        <button
          type="button"
          role="tab"
          class="tab-btn"
          data-tab="inbox"
          id="tab-inbox"
          aria-controls="events-panel"
          tabindex=${this.tab==="inbox"?"0":"-1"}
          aria-selected=${this.tab==="inbox"?"true":"false"}
          @click=${()=>void this.switchTab("inbox")}
        >
          ${this.loading&&!this.inbox.events.length&&!this.drafts.length||this.errorMessage?"Inbox":`Inbox (${s})`}
        </button>
        <button
          type="button"
          role="tab"
          class="tab-btn"
          data-tab="log"
          id="tab-log"
          aria-controls="events-panel"
          tabindex=${this.tab==="log"?"0":"-1"}
          aria-selected=${this.tab==="log"?"true":"false"}
          @click=${()=>void this.switchTab("log")}
        >
          ${this.compactMobile?"History":"Event Log"}
        </button>
        ${this.hideHeader?o`<span class="tabs-spacer"></span><div class="tabs-actions">${a}</div>`:c}
      </nav>`}

      <div class=${this.tab==="log"?"body log-view":"body"}>
        ${this.errorMessage||this.statusMessage?o`<div class="banner-wrap">
              ${this.errorMessage?o`<div class="banner error" role="alert">
                    <span>${this.compactMobile&&/network|reset|fetch|timeout|ECONN/i.test(this.errorMessage)?"Couldn't reach your computer right now. Check your connection and try again.":this.errorMessage}</span>
                    <button type="button" @click=${()=>void this.refresh()}>Try again</button>
                  </div>`:c}
              ${this.statusMessage?o`<div class="banner ok" role="status">
                    <span>${this.statusMessage}</span>
                    <span class="banner-actions">
                      ${this.statusOpenPageId?o`<button
                            type="button"
                            class="link"
                            @click=${()=>this.emitOpenPage(this.statusOpenPageId)}
                          >
                            Open record →
                          </button>`:c}
                      ${this.lastCaptured?o`<button
                            type="button"
                            class="link"
                            @click=${()=>this.emitOpenRun({eventId:this.lastCaptured.eventId,...this.lastCaptured.runId?{runId:this.lastCaptured.runId}:{}})}
                          >
                            Open run →
                          </button>`:c}
                      <button
                        type="button"
                        class="link"
                        aria-label="Dismiss message"
                        @click=${()=>{this.statusMessage="",this.statusOpenPageId=void 0,this.lastCaptured=void 0}}
                      >
                        ×
                      </button>
                    </span>
                  </div>`:c}
            </div>`:c}

        ${this.tab==="inbox"?o`<div
              id="events-panel"
              class="inbox-tabpanel"
              role="tabpanel"
              aria-labelledby="tab-inbox"
            >
              ${this.renderInboxView()}
            </div>`:o`<div
              id="events-panel"
              class="rows"
              role="tabpanel"
              aria-labelledby="tab-log"
            >
              <div class="filter-bar">
                <label for="log-label-filter">Filter by skill</label>
                <input
                  id="log-label-filter"
                  type="text"
                  name="log-label-filter"
                  placeholder="escurel:run"
                  .value=${this.logLabelFilter}
                  @input=${p=>{this.logLabelFilter=p.target.value}}
                />
                <button
                  type="button"
                  data-action="apply-log-filter"
                  @click=${()=>void this.guard(()=>this.loadEventLog(!1))}
                >
                  Apply
                </button>
              </div>
              ${this.log.events.length?o`
                    ${this.log.events.map(p=>this.renderLogEventCard(p))}
                    ${this.log.hasMore?o`<button type="button" @click=${()=>void this.guard(()=>this.loadEventLog(!0))}>
                          Load more
                        </button>`:c}
                  `:o`<div class="empty-state" role="status">
                    No events found for <code>${this.logLabelFilter||"escurel:run"}</code>.
                  </div>`}
            </div>`}
      </div>
      ${this.renderInlinePreview()}
      <escurel-trigger-dialog
        .open=${this.triggerOpen}
        .skill=${this.triggerSkill}
        .compactMobile=${this.compactMobile}
        .transport=${this.transport}
        .skills=${this.skills}
        .runtimes=${this.runtimes}
        @escurel-close=${()=>{this.triggerOpen=!1,this.triggerSkill=""}}
        @escurel-triggered=${p=>{this.lastCaptured={eventId:p.detail.eventId,...p.detail.runId?{runId:p.detail.runId}:{}},this.statusMessage=`Captured event ${p.detail.eventId}.`,this.statusOpenPageId=void 0,this.dispatchEvent(new CustomEvent("escurel-run-triggered",{bubbles:!0,composed:!0,detail:{source:"inbox-dialog",eventId:p.detail.eventId,runId:p.detail.runId}})),this.guard(()=>this.loadInbox(!1))}}
      ></escurel-trigger-dialog>
    `}};g([w({attribute:!1})],T.prototype,"transport",2),g([w({type:Boolean})],T.prototype,"hideHeader",2),g([w({type:String})],T.prototype,"initialEventId",2),g([w({type:String})],T.prototype,"initialDraftId",2),g([w({attribute:!1})],T.prototype,"outboxItems",2),g([w({type:Number})],T.prototype,"holdMs",2),g([w({type:Boolean})],T.prototype,"inlinePreview",2),g([w({type:Boolean})],T.prototype,"pushActive",2),g([w({type:Boolean,attribute:"compact-mobile",reflect:!0})],T.prototype,"compactMobile",2),g([v()],T.prototype,"tab",2),g([v()],T.prototype,"inbox",2),g([v()],T.prototype,"diagnostics",2),g([v()],T.prototype,"queueFilter",2),g([v()],T.prototype,"inboxFilter",2),g([v()],T.prototype,"selectedEventId",2),g([v()],T.prototype,"selectedDraftId",2),g([v()],T.prototype,"mobileDetailOpen",2),g([v()],T.prototype,"drafts",2),g([v()],T.prototype,"canListDrafts",2),g([v()],T.prototype,"draftDiffsById",2),g([v()],T.prototype,"draftDiffErrorsById",2),g([v()],T.prototype,"committingDraftIds",2),g([v()],T.prototype,"stackMode",2),g([v()],T.prototype,"stackQueueIds",2),g([v()],T.prototype,"stackSkippedIds",2),g([v()],T.prototype,"stackTotal",2),g([v()],T.prototype,"heldDecisions",2),g([v()],T.prototype,"lastHeldId",2),g([v()],T.prototype,"log",2),g([v()],T.prototype,"logLabelFilter",2),g([v()],T.prototype,"skills",2),g([v()],T.prototype,"runtimes",2),g([v()],T.prototype,"loading",2),g([v()],T.prototype,"errorMessage",2),g([v()],T.prototype,"statusMessage",2),g([v()],T.prototype,"statusOpenPageId",2),g([v()],T.prototype,"candidatesByEvent",2),g([v()],T.prototype,"candidatesLoadingByEvent",2),g([v()],T.prototype,"ingestDocByEvent",2),g([v()],T.prototype,"resolvedTitlesByPage",2),g([v()],T.prototype,"assignDrafts",2),g([v()],T.prototype,"assigningId",2),g([v()],T.prototype,"canDismiss",2),g([v()],T.prototype,"confirmDismissId",2),g([v()],T.prototype,"dismissingId",2),g([v()],T.prototype,"assistExpandedByEvent",2),g([v()],T.prototype,"assistMode",2),g([v()],T.prototype,"spotlightQuery",2),g([v()],T.prototype,"spotlightSkill",2),g([v()],T.prototype,"spotlightResults",2),g([v()],T.prototype,"spotlightLoading",2),g([v()],T.prototype,"spotlightTouched",2),g([v()],T.prototype,"harnessMode",2),g([v()],T.prototype,"triageTargetSelection",2),g([v()],T.prototype,"assignedTargetSelection",2),g([v()],T.prototype,"harnessStartingFor",2),g([v()],T.prototype,"harnessTriageByEvent",2),g([v()],T.prototype,"copiedForEvent",2),g([v()],T.prototype,"createSkillId",2),g([v()],T.prototype,"createTitle",2),g([v()],T.prototype,"createNotes",2),g([v()],T.prototype,"createFields",2),g([v()],T.prototype,"creating",2),g([v()],T.prototype,"previewOpen",2),g([v()],T.prototype,"previewLoading",2),g([v()],T.prototype,"previewError",2),g([v()],T.prototype,"previewPage",2),g([v()],T.prototype,"triggerOpen",2),g([w({type:String})],T.prototype,"triggerSkill",2),g([v()],T.prototype,"lastCaptured",2),g([v()],T.prototype,"triggeringEventKey",2),g([v()],T.prototype,"triggeredRunByEvent",2);customElements.get("escurel-inbox-panel")||customElements.define("escurel-inbox-panel",T);async function gd(){return import("./markdown-editor-BGKIM5L7.js")}Jn(async()=>{await gd()});function rm(r,i){return new Ce({workspace:r,...i?{targetId:i}:{}})}function im(r,i){let e=document.createElement("escurel-knowledge-explorer");return i.initialPageId&&(e.initialPageId=i.initialPageId),i.compactMobile!==void 0&&(e.compactMobile=!!i.compactMobile),e.hostCapabilities=["show-runs","open-run","open-thread"],e.transport=new Ce({workspace:i.workspace,...i.targetId?{targetId:i.targetId}:{}}),r.replaceChildren(e),e}function nm(r,i){let e=document.createElement("escurel-inspector-shell");return i.activeTab&&(e.activeTab=i.activeTab),i.initialQueryRef&&(e.initialQueryRef=i.initialQueryRef),i.defaultToolProfile&&(e.defaultToolProfile=i.defaultToolProfile),e.transport=new Ce({workspace:i.workspace,...i.targetId?{targetId:i.targetId}:{}}),r.replaceChildren(e),e}function sm(r,i){let e=document.createElement("escurel-runs-panel");return i.initialRunId&&(e.initialRunId=i.initialRunId),i.pushActive!==void 0&&(e.pushActive=i.pushActive),e.transport=new Ce({workspace:i.workspace,...i.targetId?{targetId:i.targetId}:{}}),r.replaceChildren(e),e}function om(r,i){let e=document.createElement("escurel-chat-panel");return i.channel&&(e.channel=i.channel),i.channels&&(e.channels=i.channels),e.transport=new Ce({workspace:i.workspace,...i.targetId?{targetId:i.targetId}:{}}),r.replaceChildren(e),e}function am(r,i){let e=document.createElement("escurel-inbox-panel");return i.pushActive!==void 0&&(e.pushActive=i.pushActive),i.compactMobile!==void 0&&(e.compactMobile=!!i.compactMobile),e.transport=new Ce({workspace:i.workspace,targetId:i.targetId,onOfflineStale:i.onOfflineStale}),r.replaceChildren(e),e}export{an as AGENT_SKILL_ID,ci as EscurelChat,Fe as EscurelChatPanel,Zr as EscurelDetails,T as EscurelInboxPanel,j as EscurelInspectorShell,F as EscurelKnowledgeExplorer,ut as EscurelOverview,Se as EscurelPageAsUi,pr as EscurelReviewPreview,me as EscurelRunDetail,Y as EscurelRunRail,De as EscurelRunTarget,_e as EscurelRunTranscript,K as EscurelRunsPanel,ht as EscurelSkillPage,ve as EscurelThreadCanvas,te as EscurelTriggerDialog,Qs as KNOWLEDGE_EXTRA_TOOL_NAMES,Ys as KNOWLEDGE_PROFILE_TOOL_NAMES,Js as KNOWLEDGE_PROFILE_TOOL_SET,vd as MAX_PAIRING_LINK_V3_BYTES,og as MAX_ZOOM,sg as MIN_ZOOM,Zi as NIDOREL_DARK_TOKENS,Pd as NIDOREL_LIGHT_CSS,Ji as NIDOREL_LIGHT_TOKENS,bd as PAIRING_LINK_V3_CLOCK_SKEW_TOLERANCE_SECS,Ri as PAIRING_LINK_V3_COMPANION_REFUSAL_MESSAGE,Ii as PAIRING_LINK_V3_NODE_ON_PHONE_MESSAGE,Nt as PAIRING_LINK_V3_UPDATE_MESSAGE,md as PAIRING_LINK_V3_VERSION,_i as PERSONAL_PROFILE_TOOL_NAMES,Xs as PERSONAL_PROFILE_TOOL_SET,Bo as RUN_CONTROL_LABEL,zo as RUN_CONTROL_RESULT_LABEL,Ce as TauriTransport,ln as applyExpandVizArgs,on as buildApprovalEvent,cn as buildListInstancesArgs,at as buildManualTriggerEvent,Oo as buildRunControlEvent,dn as buildSearchArgs,ad as buildThreadGraph,Ms as clampZoom,wd as classifyDesktopPairInput,kd as classifyMobilePairInput,Or as clearTauriReadCache,qo as clearTauriToolsCache,Ge as collectRecentRuns,rm as createTauriTransport,Ar as deriveCapabilities,Et as ensureMarkdownEditor,yd as extractPairingLinkFromSharedText,Kt as extractTriageParentId,xi as fieldRows,Ot as filterToolsByProfile,Ps as fitToBounds,mt as groupInboxEvents,il as isDuplicateDocumentBody,xd as isPairingLinkExpiredHint,gd as loadMarkdownEditor,Ci as looksLikePairingLink,om as mountEscurelChat,im as mountEscurelExplorer,am as mountEscurelInbox,nm as mountEscurelInspector,sm as mountEscurelRuns,pn as normalizeNeighbours,Dr as normalizeToolDescriptors,As as panToReveal,Li as parsePairingLinkV3,Cs as personIcon,hn as resolveCapabilities,Yt as sendRunControlViaTransport,Ft as splitButton,ot as summarizeOnlineRuntimes,N as theme,un as toServerNeighbourDirection,rt as trimWrappingChatPunctuation,Es as typeIcon,Lr as unwrapMcpToolResult,Fi as validateHttpsOrigin,po as validateHttpsOriginInfo,ai as zoomAboutPoint};
/*! Bundled license information:

lit-html/directive.js:
  (**
   * @license
   * Copyright 2017 Google LLC
   * SPDX-License-Identifier: BSD-3-Clause
   *)
*/
