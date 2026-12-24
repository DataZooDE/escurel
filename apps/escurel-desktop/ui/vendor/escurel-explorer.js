var ls=Object.defineProperty;var cs=Object.getOwnPropertyDescriptor;var h=(i,r,e,t)=>{for(var n=t>1?void 0:t?cs(r,e):r,s=i.length-1,a;s>=0;s--)(a=i[s])&&(n=(t?a(r,e,n):a(n))||n);return t&&n&&ls(r,e,n),n};var Ur=["list_skills","list_instances","search","resolve","expand","neighbours","update_page","delete_page","ingest_upload","provenance_ancestry"],ps=["fetch_blob","validate","capture_event","list_events","list_inbox","assign_event","dismiss_event","query_instance","list_drafts","diff_draft","promote_draft","discard_draft"],us=[...Ur,...ps],hs=new Set(Ur),gs=new Set(us);function ut(i,r){return r==="personal"?i.filter(e=>hs.has(e.name)):r==="knowledge"?i.filter(e=>gs.has(e.name)):[...i]}var ht=globalThis,gt=ht.ShadowRoot&&(ht.ShadyCSS===void 0||ht.ShadyCSS.nativeShadow)&&"adoptedStyleSheets"in Document.prototype&&"replace"in CSSStyleSheet.prototype,Zt=Symbol(),jr=new WeakMap,Ye=class{constructor(r,e,t){if(this._$cssResult$=!0,t!==Zt)throw Error("CSSResult is not constructable. Use `unsafeCSS` or `css` instead.");this.cssText=r,this.t=e}get styleSheet(){let r=this.o,e=this.t;if(gt&&r===void 0){let t=e!==void 0&&e.length===1;t&&(r=jr.get(e)),r===void 0&&((this.o=r=new CSSStyleSheet).replaceSync(this.cssText),t&&jr.set(e,r))}return r}toString(){return this.cssText}},Gr=i=>new Ye(typeof i=="string"?i:i+"",void 0,Zt),I=(i,...r)=>{let e=i.length===1?i[0]:r.reduce((t,n,s)=>t+(a=>{if(a._$cssResult$===!0)return a.cssText;if(typeof a=="number")return a;throw Error("Value passed to 'css' function must be a 'css' function result: "+a+". Use 'unsafeCSS' to pass non-literal values, but take care to ensure page security.")})(n)+i[s+1],i[0]);return new Ye(e,i,Zt)},Qr=(i,r)=>{if(gt)i.adoptedStyleSheets=r.map(e=>e instanceof CSSStyleSheet?e:e.styleSheet);else for(let e of r){let t=document.createElement("style"),n=ht.litNonce;n!==void 0&&t.setAttribute("nonce",n),t.textContent=e.cssText,i.appendChild(t)}},er=gt?i=>i:i=>i instanceof CSSStyleSheet?(r=>{let e="";for(let t of r.cssRules)e+=t.cssText;return Gr(e)})(i):i;var{is:fs,defineProperty:ms,getOwnPropertyDescriptor:vs,getOwnPropertyNames:bs,getOwnPropertySymbols:xs,getPrototypeOf:ys}=Object,ft=globalThis,Kr=ft.trustedTypes,ks=Kr?Kr.emptyScript:"",ws=ft.reactiveElementPolyfillSupport,Xe=(i,r)=>i,Je={toAttribute(i,r){switch(r){case Boolean:i=i?ks:null;break;case Object:case Array:i=i==null?i:JSON.stringify(i)}return i},fromAttribute(i,r){let e=i;switch(r){case Boolean:e=i!==null;break;case Number:e=i===null?null:Number(i);break;case Object:case Array:try{e=JSON.parse(i)}catch{e=null}}return e}},mt=(i,r)=>!fs(i,r),Yr={attribute:!0,type:String,converter:Je,reflect:!1,useDefault:!1,hasChanged:mt};Symbol.metadata??=Symbol("metadata"),ft.litPropertyMetadata??=new WeakMap;var he=class extends HTMLElement{static addInitializer(r){this._$Ei(),(this.l??=[]).push(r)}static get observedAttributes(){return this.finalize(),this._$Eh&&[...this._$Eh.keys()]}static createProperty(r,e=Yr){if(e.state&&(e.attribute=!1),this._$Ei(),this.prototype.hasOwnProperty(r)&&((e=Object.create(e)).wrapped=!0),this.elementProperties.set(r,e),!e.noAccessor){let t=Symbol(),n=this.getPropertyDescriptor(r,t,e);n!==void 0&&ms(this.prototype,r,n)}}static getPropertyDescriptor(r,e,t){let{get:n,set:s}=vs(this.prototype,r)??{get(){return this[e]},set(a){this[e]=a}};return{get:n,set(a){let d=n?.call(this);s?.call(this,a),this.requestUpdate(r,d,t)},configurable:!0,enumerable:!0}}static getPropertyOptions(r){return this.elementProperties.get(r)??Yr}static _$Ei(){if(this.hasOwnProperty(Xe("elementProperties")))return;let r=ys(this);r.finalize(),r.l!==void 0&&(this.l=[...r.l]),this.elementProperties=new Map(r.elementProperties)}static finalize(){if(this.hasOwnProperty(Xe("finalized")))return;if(this.finalized=!0,this._$Ei(),this.hasOwnProperty(Xe("properties"))){let e=this.properties,t=[...bs(e),...xs(e)];for(let n of t)this.createProperty(n,e[n])}let r=this[Symbol.metadata];if(r!==null){let e=litPropertyMetadata.get(r);if(e!==void 0)for(let[t,n]of e)this.elementProperties.set(t,n)}this._$Eh=new Map;for(let[e,t]of this.elementProperties){let n=this._$Eu(e,t);n!==void 0&&this._$Eh.set(n,e)}this.elementStyles=this.finalizeStyles(this.styles)}static finalizeStyles(r){let e=[];if(Array.isArray(r)){let t=new Set(r.flat(1/0).reverse());for(let n of t)e.unshift(er(n))}else r!==void 0&&e.push(er(r));return e}static _$Eu(r,e){let t=e.attribute;return t===!1?void 0:typeof t=="string"?t:typeof r=="string"?r.toLowerCase():void 0}constructor(){super(),this._$Ep=void 0,this.isUpdatePending=!1,this.hasUpdated=!1,this._$Em=null,this._$Ev()}_$Ev(){this._$ES=new Promise(r=>this.enableUpdating=r),this._$AL=new Map,this._$E_(),this.requestUpdate(),this.constructor.l?.forEach(r=>r(this))}addController(r){(this._$EO??=new Set).add(r),this.renderRoot!==void 0&&this.isConnected&&r.hostConnected?.()}removeController(r){this._$EO?.delete(r)}_$E_(){let r=new Map,e=this.constructor.elementProperties;for(let t of e.keys())this.hasOwnProperty(t)&&(r.set(t,this[t]),delete this[t]);r.size>0&&(this._$Ep=r)}createRenderRoot(){let r=this.shadowRoot??this.attachShadow(this.constructor.shadowRootOptions);return Qr(r,this.constructor.elementStyles),r}connectedCallback(){this.renderRoot??=this.createRenderRoot(),this.enableUpdating(!0),this._$EO?.forEach(r=>r.hostConnected?.())}enableUpdating(r){}disconnectedCallback(){this._$EO?.forEach(r=>r.hostDisconnected?.())}attributeChangedCallback(r,e,t){this._$AK(r,t)}_$ET(r,e){let t=this.constructor.elementProperties.get(r),n=this.constructor._$Eu(r,t);if(n!==void 0&&t.reflect===!0){let s=(t.converter?.toAttribute!==void 0?t.converter:Je).toAttribute(e,t.type);this._$Em=r,s==null?this.removeAttribute(n):this.setAttribute(n,s),this._$Em=null}}_$AK(r,e){let t=this.constructor,n=t._$Eh.get(r);if(n!==void 0&&this._$Em!==n){let s=t.getPropertyOptions(n),a=typeof s.converter=="function"?{fromAttribute:s.converter}:s.converter?.fromAttribute!==void 0?s.converter:Je;this._$Em=n;let d=a.fromAttribute(e,s.type);this[n]=d??this._$Ej?.get(n)??d,this._$Em=null}}requestUpdate(r,e,t,n=!1,s){if(r!==void 0){let a=this.constructor;if(n===!1&&(s=this[r]),t??=a.getPropertyOptions(r),!((t.hasChanged??mt)(s,e)||t.useDefault&&t.reflect&&s===this._$Ej?.get(r)&&!this.hasAttribute(a._$Eu(r,t))))return;this.C(r,e,t)}this.isUpdatePending===!1&&(this._$ES=this._$EP())}C(r,e,{useDefault:t,reflect:n,wrapped:s},a){t&&!(this._$Ej??=new Map).has(r)&&(this._$Ej.set(r,a??e??this[r]),s!==!0||a!==void 0)||(this._$AL.has(r)||(this.hasUpdated||t||(e=void 0),this._$AL.set(r,e)),n===!0&&this._$Em!==r&&(this._$Eq??=new Set).add(r))}async _$EP(){this.isUpdatePending=!0;try{await this._$ES}catch(e){Promise.reject(e)}let r=this.scheduleUpdate();return r!=null&&await r,!this.isUpdatePending}scheduleUpdate(){return this.performUpdate()}performUpdate(){if(!this.isUpdatePending)return;if(!this.hasUpdated){if(this.renderRoot??=this.createRenderRoot(),this._$Ep){for(let[n,s]of this._$Ep)this[n]=s;this._$Ep=void 0}let t=this.constructor.elementProperties;if(t.size>0)for(let[n,s]of t){let{wrapped:a}=s,d=this[n];a!==!0||this._$AL.has(n)||d===void 0||this.C(n,void 0,s,d)}}let r=!1,e=this._$AL;try{r=this.shouldUpdate(e),r?(this.willUpdate(e),this._$EO?.forEach(t=>t.hostUpdate?.()),this.update(e)):this._$EM()}catch(t){throw r=!1,this._$EM(),t}r&&this._$AE(e)}willUpdate(r){}_$AE(r){this._$EO?.forEach(e=>e.hostUpdated?.()),this.hasUpdated||(this.hasUpdated=!0,this.firstUpdated(r)),this.updated(r)}_$EM(){this._$AL=new Map,this.isUpdatePending=!1}get updateComplete(){return this.getUpdateComplete()}getUpdateComplete(){return this._$ES}shouldUpdate(r){return!0}update(r){this._$Eq&&=this._$Eq.forEach(e=>this._$ET(e,this[e])),this._$EM()}updated(r){}firstUpdated(r){}};he.elementStyles=[],he.shadowRootOptions={mode:"open"},he[Xe("elementProperties")]=new Map,he[Xe("finalized")]=new Map,ws?.({ReactiveElement:he}),(ft.reactiveElementVersions??=[]).push("2.1.2");var ar=globalThis,Xr=i=>i,vt=ar.trustedTypes,Jr=vt?vt.createPolicy("lit-html",{createHTML:i=>i}):void 0,ni="$lit$",xe=`lit$${Math.random().toFixed(9).slice(2)}$`,si="?"+xe,$s=`<${si}>`,Ie=document,et=()=>Ie.createComment(""),tt=i=>i===null||typeof i!="object"&&typeof i!="function",dr=Array.isArray,_s=i=>dr(i)||typeof i?.[Symbol.iterator]=="function",tr=`[ 	
\f\r]`,Ze=/<(?:(!--|\/[^a-zA-Z])|(\/?[a-zA-Z][^>\s]*)|(\/?$))/g,Zr=/-->/g,ei=/>/g,Se=RegExp(`>|${tr}(?:([^\\s"'>=/]+)(${tr}*=${tr}*(?:[^ 	
\f\r"'\`<>=]|("|')|))|$)`,"g"),ti=/'/g,ri=/"/g,oi=/^(?:script|style|textarea|title)$/i,lr=i=>(r,...e)=>({_$litType$:i,strings:r,values:e}),o=lr(1),W=lr(2),ad=lr(3),ne=Symbol.for("lit-noChange"),c=Symbol.for("lit-nothing"),ii=new WeakMap,Re=Ie.createTreeWalker(Ie,129);function ai(i,r){if(!dr(i)||!i.hasOwnProperty("raw"))throw Error("invalid template strings array");return Jr!==void 0?Jr.createHTML(r):r}var Ts=(i,r)=>{let e=i.length-1,t=[],n,s=r===2?"<svg>":r===3?"<math>":"",a=Ze;for(let d=0;d<e;d++){let l=i[d],u,g,p=-1,v=0;for(;v<l.length&&(a.lastIndex=v,g=a.exec(l),g!==null);)v=a.lastIndex,a===Ze?g[1]==="!--"?a=Zr:g[1]!==void 0?a=ei:g[2]!==void 0?(oi.test(g[2])&&(n=RegExp("</"+g[2],"g")),a=Se):g[3]!==void 0&&(a=Se):a===Se?g[0]===">"?(a=n??Ze,p=-1):g[1]===void 0?p=-2:(p=a.lastIndex-g[2].length,u=g[1],a=g[3]===void 0?Se:g[3]==='"'?ri:ti):a===ri||a===ti?a=Se:a===Zr||a===ei?a=Ze:(a=Se,n=void 0);let m=a===Se&&i[d+1].startsWith("/>")?" ":"";s+=a===Ze?l+$s:p>=0?(t.push(u),l.slice(0,p)+ni+l.slice(p)+xe+m):l+xe+(p===-2?d:m)}return[ai(i,s+(i[e]||"<?>")+(r===2?"</svg>":r===3?"</math>":"")),t]},rt=class i{constructor({strings:r,_$litType$:e},t){let n;this.parts=[];let s=0,a=0,d=r.length-1,l=this.parts,[u,g]=Ts(r,e);if(this.el=i.createElement(u,t),Re.currentNode=this.el.content,e===2||e===3){let p=this.el.content.firstChild;p.replaceWith(...p.childNodes)}for(;(n=Re.nextNode())!==null&&l.length<d;){if(n.nodeType===1){if(n.hasAttributes())for(let p of n.getAttributeNames())if(p.endsWith(ni)){let v=g[a++],m=n.getAttribute(p).split(xe),b=/([.?@])?(.*)/.exec(v);l.push({type:1,index:s,name:b[2],strings:m,ctor:b[1]==="."?ir:b[1]==="?"?nr:b[1]==="@"?sr:ze}),n.removeAttribute(p)}else p.startsWith(xe)&&(l.push({type:6,index:s}),n.removeAttribute(p));if(oi.test(n.tagName)){let p=n.textContent.split(xe),v=p.length-1;if(v>0){n.textContent=vt?vt.emptyScript:"";for(let m=0;m<v;m++)n.append(p[m],et()),Re.nextNode(),l.push({type:2,index:++s});n.append(p[v],et())}}}else if(n.nodeType===8)if(n.data===si)l.push({type:2,index:s});else{let p=-1;for(;(p=n.data.indexOf(xe,p+1))!==-1;)l.push({type:7,index:s}),p+=xe.length-1}s++}}static createElement(r,e){let t=Ie.createElement("template");return t.innerHTML=r,t}};function De(i,r,e=i,t){if(r===ne)return r;let n=t!==void 0?e._$Co?.[t]:e._$Cl,s=tt(r)?void 0:r._$litDirective$;return n?.constructor!==s&&(n?._$AO?.(!1),s===void 0?n=void 0:(n=new s(i),n._$AT(i,e,t)),t!==void 0?(e._$Co??=[])[t]=n:e._$Cl=n),n!==void 0&&(r=De(i,n._$AS(i,r.values),n,t)),r}var rr=class{constructor(r,e){this._$AV=[],this._$AN=void 0,this._$AD=r,this._$AM=e}get parentNode(){return this._$AM.parentNode}get _$AU(){return this._$AM._$AU}u(r){let{el:{content:e},parts:t}=this._$AD,n=(r?.creationScope??Ie).importNode(e,!0);Re.currentNode=n;let s=Re.nextNode(),a=0,d=0,l=t[0];for(;l!==void 0;){if(a===l.index){let u;l.type===2?u=new it(s,s.nextSibling,this,r):l.type===1?u=new l.ctor(s,l.name,l.strings,this,r):l.type===6&&(u=new or(s,this,r)),this._$AV.push(u),l=t[++d]}a!==l?.index&&(s=Re.nextNode(),a++)}return Re.currentNode=Ie,n}p(r){let e=0;for(let t of this._$AV)t!==void 0&&(t.strings!==void 0?(t._$AI(r,t,e),e+=t.strings.length-2):t._$AI(r[e])),e++}},it=class i{get _$AU(){return this._$AM?._$AU??this._$Cv}constructor(r,e,t,n){this.type=2,this._$AH=c,this._$AN=void 0,this._$AA=r,this._$AB=e,this._$AM=t,this.options=n,this._$Cv=n?.isConnected??!0}get parentNode(){let r=this._$AA.parentNode,e=this._$AM;return e!==void 0&&r?.nodeType===11&&(r=e.parentNode),r}get startNode(){return this._$AA}get endNode(){return this._$AB}_$AI(r,e=this){r=De(this,r,e),tt(r)?r===c||r==null||r===""?(this._$AH!==c&&this._$AR(),this._$AH=c):r!==this._$AH&&r!==ne&&this._(r):r._$litType$!==void 0?this.$(r):r.nodeType!==void 0?this.T(r):_s(r)?this.k(r):this._(r)}O(r){return this._$AA.parentNode.insertBefore(r,this._$AB)}T(r){this._$AH!==r&&(this._$AR(),this._$AH=this.O(r))}_(r){this._$AH!==c&&tt(this._$AH)?this._$AA.nextSibling.data=r:this.T(Ie.createTextNode(r)),this._$AH=r}$(r){let{values:e,_$litType$:t}=r,n=typeof t=="number"?this._$AC(r):(t.el===void 0&&(t.el=rt.createElement(ai(t.h,t.h[0]),this.options)),t);if(this._$AH?._$AD===n)this._$AH.p(e);else{let s=new rr(n,this),a=s.u(this.options);s.p(e),this.T(a),this._$AH=s}}_$AC(r){let e=ii.get(r.strings);return e===void 0&&ii.set(r.strings,e=new rt(r)),e}k(r){dr(this._$AH)||(this._$AH=[],this._$AR());let e=this._$AH,t,n=0;for(let s of r)n===e.length?e.push(t=new i(this.O(et()),this.O(et()),this,this.options)):t=e[n],t._$AI(s),n++;n<e.length&&(this._$AR(t&&t._$AB.nextSibling,n),e.length=n)}_$AR(r=this._$AA.nextSibling,e){for(this._$AP?.(!1,!0,e);r!==this._$AB;){let t=Xr(r).nextSibling;Xr(r).remove(),r=t}}setConnected(r){this._$AM===void 0&&(this._$Cv=r,this._$AP?.(r))}},ze=class{get tagName(){return this.element.tagName}get _$AU(){return this._$AM._$AU}constructor(r,e,t,n,s){this.type=1,this._$AH=c,this._$AN=void 0,this.element=r,this.name=e,this._$AM=n,this.options=s,t.length>2||t[0]!==""||t[1]!==""?(this._$AH=Array(t.length-1).fill(new String),this.strings=t):this._$AH=c}_$AI(r,e=this,t,n){let s=this.strings,a=!1;if(s===void 0)r=De(this,r,e,0),a=!tt(r)||r!==this._$AH&&r!==ne,a&&(this._$AH=r);else{let d=r,l,u;for(r=s[0],l=0;l<s.length-1;l++)u=De(this,d[t+l],e,l),u===ne&&(u=this._$AH[l]),a||=!tt(u)||u!==this._$AH[l],u===c?r=c:r!==c&&(r+=(u??"")+s[l+1]),this._$AH[l]=u}a&&!n&&this.j(r)}j(r){r===c?this.element.removeAttribute(this.name):this.element.setAttribute(this.name,r??"")}},ir=class extends ze{constructor(){super(...arguments),this.type=3}j(r){this.element[this.name]=r===c?void 0:r}},nr=class extends ze{constructor(){super(...arguments),this.type=4}j(r){this.element.toggleAttribute(this.name,!!r&&r!==c)}},sr=class extends ze{constructor(r,e,t,n,s){super(r,e,t,n,s),this.type=5}_$AI(r,e=this){if((r=De(this,r,e,0)??c)===ne)return;let t=this._$AH,n=r===c&&t!==c||r.capture!==t.capture||r.once!==t.once||r.passive!==t.passive,s=r!==c&&(t===c||n);n&&this.element.removeEventListener(this.name,this,t),s&&this.element.addEventListener(this.name,this,r),this._$AH=r}handleEvent(r){typeof this._$AH=="function"?this._$AH.call(this.options?.host??this.element,r):this._$AH.handleEvent(r)}},or=class{constructor(r,e,t){this.element=r,this.type=6,this._$AN=void 0,this._$AM=e,this.options=t}get _$AU(){return this._$AM._$AU}_$AI(r){De(this,r)}};var Ss=ar.litHtmlPolyfillSupport;Ss?.(rt,it),(ar.litHtmlVersions??=[]).push("3.3.3");var di=(i,r,e)=>{let t=e?.renderBefore??r,n=t._$litPart$;if(n===void 0){let s=e?.renderBefore??null;t._$litPart$=n=new it(r.insertBefore(et(),s),s,void 0,e??{})}return n._$AI(i),n};var cr=globalThis,R=class extends he{constructor(){super(...arguments),this.renderOptions={host:this},this._$Do=void 0}createRenderRoot(){let r=super.createRenderRoot();return this.renderOptions.renderBefore??=r.firstChild,r}update(r){let e=this.render();this.hasUpdated||(this.renderOptions.isConnected=this.isConnected),super.update(r),this._$Do=di(e,this.renderRoot,this.renderOptions)}connectedCallback(){super.connectedCallback(),this._$Do?.setConnected(!0)}disconnectedCallback(){super.disconnectedCallback(),this._$Do?.setConnected(!1)}render(){return ne}};R._$litElement$=!0,R.finalized=!0,cr.litElementHydrateSupport?.({LitElement:R});var Rs=cr.litElementPolyfillSupport;Rs?.({LitElement:R});(cr.litElementVersions??=[]).push("4.2.2");var F=I`
  :host {
    --escurel-skill: var(--vscode-charts-purple, #6D28D9);
    --escurel-instance: var(--vscode-charts-blue, #0B4F4A);
    --escurel-event: var(--vscode-charts-orange, #B45309);
    --escurel-run: var(--vscode-charts-green, #047857);
    --escurel-run-failed: var(--vscode-errorForeground, #B91C1C);
    /* One colour for every rule: in high contrast that is contrastBorder, otherwise rules alternated
       between it and the widget border. Outer leaf falls back to Nidorel Light border. */
    --escurel-border: var(
      --vscode-contrastBorder,
      var(--vscode-widget-border, var(--vscode-panel-border, #E2E8F0))
    );
    --escurel-muted: var(--vscode-descriptionForeground, #475569);
    color: var(--vscode-foreground, #0F172A);
    font-family: var(--vscode-font-family, system-ui, -apple-system, sans-serif);
    font-size: var(--vscode-font-size, 13px);
    background: var(--vscode-editor-background, #FFFFFF);
    display: block;
  }
  button {
    font: inherit;
    color: inherit;
    background: none;
    /* High-contrast themes paint buttons black on black and rely on this border to
       show where one is; VS Code sets both tokens only there, so light and dark
       stay borderless. A transparent border here made every button in every
       webview indistinguishable from text in high contrast. */
    border: 1px solid var(--vscode-button-border, var(--vscode-contrastBorder, transparent));
    border-radius: 2px;
    padding: 2px 8px;
    cursor: pointer;
  }
  button:focus-visible {
    outline: 1px solid var(--vscode-focusBorder, #0B4F4A);
    outline-offset: 1px;
  }
  /* The one thing to do on a page: the filled button of the VS Code theme (Nidorel teal outside VS Code). */
  button.primary {
    background: var(--vscode-button-background, #0B4F4A);
    color: var(--vscode-button-foreground, #FFFFFF);
  }
  button.primary:hover {
    background: var(--vscode-button-hoverBackground, #093E3A);
  }
  .chip {
    display: inline-block;
    padding: 0 6px;
    border-radius: 9px;
    font-size: 0.85em;
    line-height: 1.6;
    background: var(--vscode-badge-background, #F8FAFC);
    color: var(--vscode-badge-foreground, #0F172A);
    /* High contrast drops the fill; the outline keeps it a chip. Transparent elsewhere. */
    border: 1px solid var(--vscode-contrastBorder, transparent);
  }
  .muted {
    color: var(--escurel-muted);
  }
  @keyframes escurel-spin {
    to {
      transform: rotate(360deg);
    }
  }
  @keyframes escurel-progress-slide {
    0% {
      transform: translateX(-100%);
    }
    100% {
      transform: translateX(320%);
    }
  }
  .escurel-spinner {
    display: inline-block;
    width: 12px;
    height: 12px;
    border: 1.75px solid currentColor;
    border-right-color: transparent;
    border-radius: 50%;
    vertical-align: -2px;
    margin-right: 6px;
    flex-shrink: 0;
    animation: escurel-spin 0.7s linear infinite;
  }
  .escurel-progress-bar {
    position: sticky;
    top: 0;
    left: 0;
    right: 0;
    z-index: 20;
    height: 2px;
    width: 100%;
    overflow: hidden;
    background: color-mix(in srgb, var(--vscode-button-background, #0B4F4A) 15%, transparent);
    pointer-events: none;
    flex-shrink: 0;
  }
  .escurel-progress-bar::after {
    content: '';
    display: block;
    height: 100%;
    width: 32%;
    border-radius: 999px;
    background: var(--vscode-button-background, #0B4F4A);
    animation: escurel-progress-slide 1.15s cubic-bezier(0.4, 0, 0.2, 1) infinite;
  }
  button.btn-busy {
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }
  /* For people who ask the system for less motion. */
  @media (prefers-reduced-motion: reduce) {
    *,
    *::before,
    *::after {
      animation: none !important;
      transition: none !important;
      scroll-behavior: auto !important;
    }
  }
  /* When the system forces colours, state must not rest on fills: keep every chip, badge and button
     outlined, in the system's own colours. */
  @media (forced-colors: active) {
    .chip,
    .badge,
    button {
      border: 1px solid ButtonText;
      forced-color-adjust: auto;
    }
  }
`,bt=I`
  .split {
    position: relative;
    display: inline-flex;
    vertical-align: middle;
  }
  .split .primary,
  .split .chevron {
    border: 1px solid var(--vscode-button-border, var(--vscode-contrastBorder, transparent));
    padding: 2px 10px;
    color: var(--vscode-button-foreground, #FFFFFF);
  }
  .split .primary {
    border-radius: 2px 0 0 2px;
  }
  .split .chevron {
    border-radius: 0 2px 2px 0;
    padding: 2px 6px;
    border-left: 1px solid var(--vscode-editor-background, #FFFFFF);
  }
  .skill-button .primary,
  .skill-button .chevron {
    /* Dark and high-contrast themes define charts.purple as a LIGHT purple, which made the white
       label about 3:1. Mixing in black keeps the hue and the label above 4.5:1 in every theme. */
    background: color-mix(in srgb, var(--escurel-skill) 62%, black);
  }
  .instance-button .primary {
    background: var(--vscode-button-secondaryBackground, #F8FAFC);
    color: var(--escurel-instance);
    font-weight: 600;
  }
  .instance-button .chevron {
    background: var(--vscode-button-secondaryBackground, #F8FAFC);
    color: var(--escurel-skill);
  }
  .split [role='menu'] {
    position: absolute;
    top: calc(100% + 4px);
    left: 0;
    z-index: 5;
    min-width: 240px;
    margin: 0;
    padding: 4px 0;
    list-style: none;
    background: var(--vscode-menu-background, var(--vscode-editorWidget-background, #FFFFFF));
    color: var(--vscode-menu-foreground, var(--vscode-foreground, #0F172A));
    border: 1px solid var(--vscode-menu-border, var(--escurel-border));
    box-shadow: 0 2px 8px var(--vscode-widget-shadow, rgba(15, 23, 42, 0.12));
  }
  .split [role='menu'].up {
    top: auto;
    bottom: calc(100% + 4px);
  }
  .split [role='menuitem'] {
    display: block;
    width: 100%;
    text-align: left;
    padding: 4px 12px;
    border: 0;
    border-radius: 0;
    color: inherit;
  }
  .split [role='menuitem']:hover,
  .split [role='menuitem']:focus-visible {
    background: var(--vscode-menu-selectionBackground, var(--vscode-list-hoverBackground, #F8FAFC));
    color: var(--vscode-menu-selectionForeground, inherit);
    outline: 1px solid var(--vscode-focusBorder, #0B4F4A);
    outline-offset: -1px;
  }
  .split .menu-header {
    padding: 2px 12px 6px;
    font-size: 0.85em;
    color: var(--escurel-muted);
  }
`,li=I`
  escurel-field {
    display: contents;
  }
  .field {
    display: grid;
    grid-template-columns: minmax(120px, 180px) 1fr;
    gap: 4px 12px;
    align-items: center;
    padding: 4px 0;
    border-bottom: 1px solid var(--escurel-border);
  }
  .name {
    color: var(--escurel-muted);
  }
  .required {
    color: var(--vscode-editorWarning-foreground, #B45309);
  }
  .badge {
    border: 1px solid var(--escurel-border);
    border-radius: 9px;
    padding: 0 8px;
  }
  .links {
    display: inline-flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .markdown {
    white-space: pre-wrap;
    font-family: var(--vscode-editor-font-family, ui-monospace, SFMono-Regular, monospace);
  }
  input,
  textarea {
    font: inherit;
    color: var(--vscode-input-foreground, #0F172A);
    background: var(--vscode-input-background, #FFFFFF);
    border: 1px solid var(--vscode-input-border, var(--escurel-border));
    border-radius: 2px;
    padding: 2px 6px;
  }
  input:disabled,
  textarea:disabled {
    opacity: 0.8;
  }
`;var Is=Object.freeze({"--vscode-font-family":'system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif',"--vscode-font-size":"13px","--vscode-editor-font-family":"ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace","--vscode-editor-background":"#FFFFFF","--vscode-sideBar-background":"#F8FAFC","--vscode-editorWidget-background":"#F8FAFC","--vscode-menu-background":"#FFFFFF","--vscode-menu-foreground":"#0F172A","--vscode-menu-border":"#E2E8F0","--vscode-menu-selectionBackground":"#F1F5F9","--vscode-menu-selectionForeground":"#0F172A","--vscode-foreground":"#0F172A","--vscode-descriptionForeground":"#475569","--vscode-widget-border":"#E2E8F0","--vscode-panel-border":"#E2E8F0","--vscode-focusBorder":"#0B4F4A","--vscode-button-background":"#0B4F4A","--vscode-button-foreground":"#FFFFFF","--vscode-button-hoverBackground":"#093E3A","--vscode-button-secondaryBackground":"#F8FAFC","--vscode-button-secondaryForeground":"#0F172A","--vscode-button-secondaryHoverBackground":"#E2E8F0","--vscode-badge-background":"#F1F5F9","--vscode-badge-foreground":"#0F172A","--vscode-input-background":"#FFFFFF","--vscode-input-foreground":"#0F172A","--vscode-input-border":"#CBD5E1","--vscode-list-hoverBackground":"#F1F5F9","--vscode-editor-inactiveSelectionBackground":"#E2E8F0","--vscode-textLink-foreground":"#0B4F4A","--vscode-textLink-activeForeground":"#093E3A","--vscode-textBlockQuote-background":"#F8FAFC","--vscode-textCodeBlock-background":"#F8FAFC","--vscode-charts-purple":"#6D28D9","--vscode-charts-blue":"#0B4F4A","--vscode-charts-orange":"#B45309","--vscode-charts-green":"#047857","--vscode-errorForeground":"#B91C1C","--vscode-editorWarning-foreground":"#B45309","--vscode-editorInfo-foreground":"#0B4F4A","--vscode-widget-shadow":"rgba(15, 23, 42, 0.08)"}),wd=`:root {
${Object.entries(Is).map(([i,r])=>`  ${i}: ${r};`).join(`
`)}
}`;var Ee=class extends Error{constructor(r,e){super(r),this.name="EscurelRpcError",this.code=e}};function ci(i){return i!==null&&typeof i=="object"?i:void 0}function xt(i,r="The request failed."){if(i instanceof Ee)return i;if(typeof i=="string")return new Ee(i||r);let e=ci(i),t=[ci(e?.data)?.code,e?.code].find(s=>typeof s=="string"&&s!==""),n=typeof e?.message=="string"&&e.message?e.message:r;return new Ee(n,t)}function K(i){return i instanceof Error?i.message:String(i)}function Es(i){if(!(i.label_skill!=="escurel:run-control-result"||!i.body))try{let r=JSON.parse(i.body);if(!r||typeof r!="object")return;let e=r;if(typeof e.action!="string"||typeof e.outcome!="string")return;let t=i.provenance?.control;return{action:e.action,outcome:e.outcome,runId:typeof e.run_id=="string"?e.run_id:null,detail:typeof e.detail=="string"?e.detail:null,newRunId:typeof e.new_run_id=="string"?e.new_run_id:void 0,requestEventId:typeof t?.request_event_id=="string"?t.request_event_id:void 0}}catch{return}}function nt(i){switch(i.outcome){case"cancelled":return"Run cancelled.";case"injected":return"Message sent. The agent reads it as its next turn.";case"unsupported":return`This agent${i.detail?` (${i.detail})`:""} cannot take a message while it runs.`;case"not_live":return`That run is not running any more${i.detail?` (${i.detail})`:""}.`;case"requeued":{let r=i.action==="retry"?"Retried":"Requeued";return i.newRunId?`${r}; a new run has started.`:`${r}.`}case"paused":return"Agents paused.";case"resumed":return"Agents resumed.";case"refused":return i.detail?`The runner refused: ${i.detail}.`:"The runner refused that request.";default:return i.outcome}}function Cs(i,r){for(let e of i){let t=Es(e);if(t?.action===r.action&&t.requestEventId===r.eventId&&(!r.runId||t.runId===r.runId))return t}}async function pi(i,r,e=5){let t;for(let n=0;n<e;n+=1){let{events:s,next_cursor:a,has_more:d}=await i(t),l=Cs(s,r);if(l)return l;if(!d||!a)return;t=a}}async function ui(i){let r=i.now()+i.timeoutMs,e=!1;for(;!i.cancelled()&&i.now()<r;){try{let t=await i.find();if(e=!1,t!==void 0)return{kind:"result",result:t}}catch{e=!0}if(i.cancelled())break;await i.sleep(i.intervalMs)}return i.cancelled()?{kind:"cancelled"}:{kind:"timeout",lookupFailed:e}}function As(i,r){return r&&(i===9||i===10)?!1:i<=31||i>=127&&i<=159||i>=8203&&i<=8207||i>=8234&&i<=8238||i>=8288&&i<=8292||i>=8294&&i<=8297||i===65279}function pr(i,r){let e="";for(let t of i)As(t.codePointAt(0),r)||(e+=t);return e}function _(i,r=400){i.length>r*8&&(i=i.slice(0,r*8));let e=pr(i.replace(/[\t\n\r]+/g," "),!1).replace(/\s+/g," ").trim(),t=[...e];return t.length<=r?e:`${t.slice(0,r-1).join("")}\u2026`}function ge(i,r=4e3){i.length>r*4&&(i=i.slice(0,r*4));let e=[...pr(i.replace(/\r\n?/g,`
`),!0)];return e.length<=r?e.join(""):e.slice(0,r).join("")}function hi(i,r=400){return[...pr(i.length>r*4?i.slice(0,r*4):i,!1)].slice(0,r).join("")}function Ce(i){return i.split("/").pop().replace(/\.md$/,"")}function B(i,r){let e=Ce(i);if(r)return _(e.startsWith(`${r}__`)?e.slice(r.length+2):e,160);let t=e.indexOf("__");return _(t>=0?e.slice(t+2):e,160)}var ur=8192;function Ps(i,r){let e=(r??"").trim().toLowerCase(),t=i?.harnesses?.find(n=>n.name.trim().toLowerCase()===e);return typeof t?.supports_inject=="boolean"?t.supports_inject:void 0}function gi(i){if(i.status!=="running")return;let r=i.harness?.trim();if(!r)return{available:!1,reason:"This run does not say which agent runs it, so it cannot be steered from here."};switch(Ps(i.heldBy,r)){case!0:return{available:!0};case!1:return{available:!1,reason:`The ${r} agent cannot take a message while it runs.`};case void 0:return{available:!0,hint:`Whether the ${r} agent can take a message is not known here; the runner says if it cannot.`}}}function st(i){if(!i.trim())return"Write a message first.";if(new TextEncoder().encode(i).length>ur)return"The message is too long: at most 8 KiB."}function fi(i){switch(i.kind){case"refused":return{sent:!1,message:i.message};case"result":return{sent:i.result.outcome==="injected",message:nt(i.result)};case"timeout":return{sent:!0,message:i.lookupFailed?"Sent, but the answer could not be read. The run shows the message if it arrived.":"Sent. The runner has not answered yet; the run shows the message when it arrives."};case"cancelled":return{sent:!1,message:"Not sent."}}}var Ms="escurel:run-control",Fs="escurel:run-control-result";function se(i){let r=i.filter(s=>s.status==="online"),e=new Map,t=0,n=0;for(let s of r){t+=s.live_runs??0,n+=s.max_concurrent??0;for(let a of s.harnesses??[]){if(a.available===!1)continue;let d=a.name.trim().toLowerCase();if(!d)continue;let l=e.get(d);l?l.supports_inject!==!0&&a.supports_inject===!0&&e.set(d,a):e.set(d,a)}}return{onlineCount:r.length,onlineRunners:r,harnesses:[...e.values()],liveRuns:t,maxConcurrent:n}}function yt(i){let r=i.skill.trim();if(!r)throw new Error("A skill name is required to trigger a run.");let e=i.pageId?.trim(),t=i.harness?.trim(),n=i.title?.trim()||(e?B(e):"Started from the workbench"),s=i.body?.trim()||"Started from the workbench.";return{label_skill:r,...e?{instance_page_id:e}:{},source:"workbench",mime:"text/plain",title:n,body:s,provenance:{manual:{mode:i.mode,...t?{harness:t}:{}}}}}function mi(i){let r=i.skill.trim(),e=i.planRunId.trim();if(!r)throw new Error("A skill name is required to approve a plan.");if(!e)throw new Error("Approving a plan needs the plan run id.");let t=i.pageId?.trim(),n=i.harness?.trim();return{label_skill:r,...t?{instance_page_id:t}:{},source:"workbench",mime:"text/plain",title:t?B(t):"Started from the workbench",body:"Started from the workbench.",provenance:{manual:{mode:"run",...n?{harness:n}:{},approved_plan_run_id:e}}}}function Ls(i){let r={action:i.action};if(i.action==="cancel"||i.action==="retry"||i.action==="inject"){let t=i.runId.trim();if(!t)throw new Error(`${i.action} needs the run (a run id)`);r.run_id=t}if(i.action==="inject"){let t=st(i.text);if(t)throw new Error(`inject needs a message: ${t}`);r.text=i.text}else if(i.action==="requeue"){let t=i.eventId.trim();if(!t)throw new Error("requeue needs the dead-lettered event (an event id)");r.event_id=t}let e=i.reason?.trim();return e&&(r.reason=e),{label_skill:Ms,kind:"system",source:"workbench",mime:"application/json",body:JSON.stringify(r)}}async function kt(i,r,e={}){if(!i.captureEvent||!i.listEvents)return{kind:"refused",message:"Run controls are not exposed by this transport."};let t;try{t=(await i.captureEvent(Ls(r))).event_id}catch(s){return{kind:"refused",message:s instanceof Error?s.message:String(s)}}let n="runId"in r?r.runId:void 0;return ui({find:()=>pi(s=>i.listEvents({label_skill:Fs,newest_first:!0,include_system:!0,limit:50,...s?{cursor:s}:{}}),{eventId:t,action:r.action,...n?{runId:n}:{}}),now:e.now??Date.now,sleep:e.sleep??(s=>new Promise(a=>setTimeout(a,s))),timeoutMs:e.timeoutMs??3e4,intervalMs:e.intervalMs??500,cancelled:e.cancelled??(()=>!1)})}var vi="escurel-agent";function hr(i,r){let e=new Set(r),t=i.is_admin===!0||i.role==="admin",n=s=>e.has(s);return{isAdmin:t,subject:i.subject,...typeof i.tenant=="string"?{tenant:i.tenant}:{},...typeof i.workspace=="string"?{workspace:i.workspace}:{},...typeof i.service=="string"?{service:i.service}:{},availableTools:[...e].sort((s,a)=>s.localeCompare(a)),hasRuns:n("list_events")||n("list_lineage")||n("get_run_tool_calls"),hasChat:n("list_messages")&&n("append_message"),hasAgents:n("list_instances")&&(n("usage_report")||n("list_runtimes")||n("list_events")),hasRuntimes:n("list_runtimes"),hasBackends:t&&(n("list_credentials")||n("list_endpoints")||n("validate_bindings")||n("list_packs")),hasWebhooks:t&&n("admin_webhook_deliveries"),hasInbox:n("list_inbox"),hasCaptureEvent:n("capture_event"),hasAssignEvent:n("assign_event"),hasDismissEvent:n("dismiss_event"),hasRunControl:n("capture_event")&&n("list_events")}}function gr(i){return Array.isArray(i)?i.flatMap(r=>typeof r=="string"?[{name:r}]:r&&typeof r=="object"&&typeof r.name=="string"?[r]:[]):i&&typeof i=="object"&&Array.isArray(i.tools)?gr(i.tools):[]}function bi(i){if(i&&typeof i=="object"){let r=i;if(r.isError){let t=(Array.isArray(r.content)?r.content:[]).find(s=>typeof s=="object"&&s!==null&&"text"in s&&typeof s.text=="string"),n=r.structuredContent;throw xt({message:t?.text,code:n?.code},"MCP tool call failed")}if("structuredContent"in r&&r.structuredContent!==void 0)return r.structuredContent;if(Array.isArray(r.content)){let e=r.content.find(t=>typeof t=="object"&&t!==null&&"text"in t&&typeof t.text=="string");if(e)try{return JSON.parse(e.text)}catch{return e.text}}}return i}function xi(i,r){let e={q:i};return r&&(r.k!==void 0&&(e.k=r.k),r.granularity!==void 0&&(e.granularity=r.granularity),r.page_kind!==void 0&&(e.page_kind=r.page_kind),r.skill!==void 0&&r.skill!==""&&(e.skill=r.skill),r.filter!==void 0&&(e.filter=r.filter)),e}function yi(i,r,e){let t={skill_id:i};if(r&&(t.cursor=r),e){let n=Object.entries(e);n[0]&&(t.frontmatter_key=n[0][0],t.frontmatter_value=n[0][1])}return t}function ki(i="both"){return i==="inbound"||i==="in"?"in":i==="outbound"||i==="out"?"out":"both"}function wi(i,r){if(r&&typeof r=="object"){let e=r;if(Array.isArray(e.edges)){let s=[],a=[];for(let d of e.edges){if(!d||typeof d!="object")continue;let l=typeof d.src_page=="string"?d.src_page:void 0,u=typeof d.dst_page=="string"?d.dst_page:void 0,g=typeof d.link_skill=="string"?d.link_skill:void 0;u===i&&l&&l!==i?s.push({page_id:l,skill:g,direction:"inbound",link_type:"wikilink"}):l===i&&u?a.push({page_id:u,skill:g,direction:"outbound",link_type:"wikilink"}):l&&l!==i?s.push({page_id:l,skill:g,direction:"inbound",link_type:"wikilink"}):u&&u!==i&&a.push({page_id:u,skill:g,direction:"outbound",link_type:"wikilink"})}return{page_id:i,inbound:s,outbound:a}}let t=Array.isArray(e.inbound)?e.inbound:Array.isArray(e.backlinks)?e.backlinks:[],n=Array.isArray(e.outbound)?e.outbound:Array.isArray(e.links)?e.links:[];return{page_id:typeof e.page_id=="string"?e.page_id:i,inbound:t,outbound:n}}return{page_id:i,inbound:[],outbound:[]}}async function $i(i){if(i.getCapabilities)return i.getCapabilities();let[r,e]=await Promise.all([i.whoami().catch(()=>({subject:"local",is_admin:!1})),i.listTools().catch(()=>[])]);return hr(r,e)}function Bs(){let r=globalThis.__TAURI__?.core?.invoke;if(!r)throw new Error("window.__TAURI__.core.invoke is not available");return r}var fe=class{constructor(r){this.workspace=r.workspace,this.invoke=r.invoke??Bs()}async rpc(r){try{return await this.invoke("mcp_call_cmd",r)}catch(e){throw xt(e,"The Escurel daemon did not answer.")}}async callTool(r,e={}){let t=await this.rpc({workspace:this.workspace,method:"tools/call",params:{name:r,arguments:e}});return bi(t)}whoami(){return this.callTool("whoami")}async listTools(){return(await this.listToolDescriptors()).map(r=>r.name)}async listToolDescriptors(){let r=await this.rpc({workspace:this.workspace,method:"tools/list",params:{}});return gr(r)}async getCapabilities(){let[r,e]=await Promise.all([this.whoami().catch(()=>({subject:"local",is_admin:!1})),this.listTools().catch(()=>[])]);return hr(r,e)}async listSkills(){let r=await this.callTool("list_skills");return Array.isArray(r)?r:r?.skills??[]}listInstances(r,e,t){return this.callTool("list_instances",yi(r,e,t))}expand(r,e,t,n){let s={page_id:r};return e!==void 0&&(s.full=e),t!==void 0&&(s.raw=t),n&&(s.render_viz=!0),this.callTool("expand",s)}search(r,e){return this.callTool("search",xi(r,e))}resolve(r){return this.callTool("resolve",{wikilink:r})}async neighbours(r,e="both"){let t=await this.callTool("neighbours",{page_id:r,direction:ki(e)});return wi(r,t)}updatePage(r,e,t,n){return this.callTool("update_page",{page_id:r,content:e,base_sha256:t})}deletePage(r){return this.callTool("delete_page",{page_id:r})}async listDrafts(){let r=await this.callTool("list_drafts");return Array.isArray(r)?r:r?.drafts??[]}async getDraft(r){let e=await this.callTool("get_draft",{draft_id:r});return"draft"in e?e.draft:e}diffDraft(r){return this.callTool("diff_draft",{draft_id:r})}promoteDraft(r){return this.callTool("promote_draft",{draft_id:r})}discardDraft(r){return this.callTool("discard_draft",{draft_id:r})}async listAgents(){return(await this.callTool("list_instances",{skill_id:vi,limit:100}))?.instances??[]}usageReport(r){return this.callTool("usage_report",{...r})}listRuntimes(){return this.callTool("list_runtimes",{})}listEvents(r){return this.callTool("list_events",{...r})}listInbox(r={}){return this.callTool("list_inbox",{...r})}captureEvent(r){return this.callTool("capture_event",{...r})}assignEvent(r,e){return this.callTool("assign_event",{event_id:r,instance_page_id:e})}dismissEvent(r){return this.callTool("dismiss_event",{event_id:r})}sendRunControl(r,e){return kt(this,r,e)}listLineage(r){return this.callTool("list_lineage",{...r})}getRunToolCalls(r){return this.callTool("get_run_tool_calls",{...r})}fetchRunTranscript(r){return this.callTool("fetch_blob",{run_id:r})}listMessages(r){return this.callTool("list_messages",{...r})}appendMessage(r){return this.callTool("append_message",{...r})}listCredentials(){return this.callTool("list_credentials",{})}listEndpoints(){return this.callTool("list_endpoints",{})}validateEndpoints(){return this.callTool("validate_endpoints",{})}validateBindings(){return this.callTool("validate_bindings",{})}queryInstance(r){return this.callTool("query_instance",{...r})}listPacks(){return this.callTool("list_packs",{})}listWebhookDeliveries(r){return this.callTool("admin_webhook_deliveries",r!==void 0?{limit:r}:{})}};var Ds={attribute:!0,type:String,converter:Je,reflect:!1,hasChanged:mt},zs=(i=Ds,r,e)=>{let{kind:t,metadata:n}=e,s=globalThis.litPropertyMetadata.get(n);if(s===void 0&&globalThis.litPropertyMetadata.set(n,s=new Map),t==="setter"&&((i=Object.create(i)).wrapped=!0),s.set(e.name,i),t==="accessor"){let{name:a}=e;return{set(d){let l=r.get.call(this);r.set.call(this,d),this.requestUpdate(a,l,i,!0,d)},init(d){return d!==void 0&&this.C(a,void 0,i,d),d}}}if(t==="setter"){let{name:a}=e;return function(d){let l=this[a];r.call(this,d),this.requestUpdate(a,l,i,!0,d)}}throw Error("Unsupported decorator location: "+t)};function y(i){return(r,e)=>typeof e=="object"?zs(i,r,e):((t,n,s)=>{let a=n.hasOwnProperty(s);return n.constructor.createProperty(s,t),a?Object.getOwnPropertyDescriptor(n,s):void 0})(i,r,e)}function f(i){return y({...i,state:!0,attribute:!1})}function $t(i){let r=[];for(let e of i??[])e.kind!=="event"||!e.event||!e.label.trim()||r.push({skill:_(e.event,100),label:_(e.label,80)});return r}var _i=200,Os=40,fr=500,Ns=100,Hs=50,qs=4e3;function Tt(i){return i==null?"":typeof i=="string"?_(i,fr):typeof i=="number"||typeof i=="boolean"?String(i):_(JSON.stringify(i)??"",fr)}var _t=i=>i&&typeof i=="object"&&!Array.isArray(i)?i:void 0;function Vs(i){let r=_t(i);return r?{code:typeof r.code=="string"?r.code:"source_unavailable",message:typeof r.message=="string"?_(r.message,fr):Tt(i)}:{code:"source_unavailable",message:Tt(i)}}function Ti(i,r){if(r==="document"){let s=i.blocks??[],a=s.slice(0,Hs).map(l=>({anchor:_(String(l.anchor),80),text:ge(String(l.content),qs)})),d=typeof i.chunks_total=="number"?i.chunks_total:s.length;return{kind:"document",readOnly:!0,chunks:a,total:d,truncated:i.chunks_truncated===!0||d>a.length}}let e=_t(i.backend_projection);if(!e)return;let t=typeof e.view=="string"?e.view:typeof e.source=="string"?e.source:"";if(e.issue!==void 0)return{kind:"issue",readOnly:!0,source:t,...Vs(e.issue)};if(Array.isArray(e.rows)){let s=e.rows.length>_i,a=e.rows.slice(0,_i).map(l=>_t(l)??{}),d=[];for(let l of a)for(let u of Object.keys(l))d.length<Os&&!d.includes(u)&&d.push(u);return{kind:"rows",readOnly:!0,source:t,columns:d.map(l=>_(l,80)),rows:a.map(l=>d.map(u=>Tt(l[u]))),truncated:e.truncated===!0||s}}let n=_t(e.fields);if(n)return{kind:"fields",readOnly:!0,source:t,fields:Object.entries(n).slice(0,Ns).map(([s,a])=>({name:_(s,80),value:Tt(a)}))}}function St(i){switch(i){case"markdown":return"Pages in this knowledge base";case"sql_view":return"SQL table";case"openapi":return"REST API";case"mcp":return"MCP tool";case"document":return"Uploaded documents";default:return i}}function Si(i){let r=/^P(?:(\d+)Y)?(?:(\d+)M)?(?:(\d+)W)?(?:(\d+)D)?(?:T(?:(\d+)H)?(?:(\d+)M)?)?$/.exec(i.trim());if(!r||i.trim()==="P"||i.trim().endsWith("T"))return;let t=["year","month","week","day","hour","minute"].map((n,s)=>{let a=Number(r[s+1]??0);return a>0?`${a} ${n}${a===1?"":"s"}`:""}).filter(Boolean);return t.length?t.join(" "):void 0}var Rt=864e5;function Ws(i){let r=/^P(?:(\d+)Y)?(?:(\d+)M)?(?:(\d+)W)?(?:(\d+)D)?(?:T(?:(\d+)H)?(?:(\d+)M)?(?:(\d+)S)?)?$/.exec(i.trim());if(!r||i.trim()==="P"||i.trim().endsWith("T"))return;let e=t=>Number(r[t]??0);return e(1)*365*Rt+e(2)*30*Rt+e(3)*7*Rt+e(4)*Rt+e(5)*36e5+e(6)*6e4+e(7)*1e3}var Ii=/^\d{4}-\d{2}-\d{2}$/,Ri=i=>{if(!i)return;let r=Date.parse(Ii.test(i.trim())?`${i.trim()}T00:00:00Z`:i);return Number.isNaN(r)?void 0:r};function It(i,r){let e=[],t=g=>typeof g=="string"?_(g,80):"",n=t(i.verified),s=t(i.generated),a=t(i.status),d=t(i.stale_after),l=!1;if(d){let g=Ws(d),p=Ri(n);if(g!==void 0&&p!==void 0)l=p+g<r;else if(g===void 0){let v=Ri(d);v!==void 0&&(l=v<r)}}l&&e.push("stale"),n&&e.push(`verified ${n}`),s&&e.push(Ii.test(s)?`generated ${s}`:`generated by ${s}`),a&&e.push(`status ${a}`),d&&e.push(`stale after ${Si(d)??d}`);let u=Array.isArray(i.sources)?i.sources.length:0;return u&&e.push(`${u} ${u===1?"source":"sources"}`),{facts:e,stale:l}}var Et=i=>typeof i=="object"&&i!==null&&!Array.isArray(i);function Ei(i){if(!Et(i)||i.instances!=="rows")return;let r=Et(i.linked)?i.linked:{},e=Et(i.issue)?i.issue:typeof i.issue=="string"?{code:"source_unavailable",message:i.issue}:void 0,t={sourceFields:Et(i.source)?Object.keys(i.source):[],linked:{enabled:r.enabled===!0,exists:r.exists===!0,orphan:r.orphan===!0}};return typeof i.fetched_at=="string"&&(t.fetchedAt=i.fetched_at),i.trust==="external"&&(t.external=i.kind==="mcp"?"MCP":"REST"),(i.trust==="external"||i.writable_via==="write_back")&&(typeof i.etag=="string"&&(t.etag=i.etag),Array.isArray(i.writable_columns)&&(t.writableColumns=i.writable_columns.filter(n=>typeof n=="string"))),e&&typeof e.code=="string"&&typeof e.message=="string"&&(t.issue={code:e.code,message:e.message}),t}function Ct(i,r){if(!i)return!1;if(i.sourceFields.includes(r.name))return!0;let e=i.issue?.code==="source_unavailable"&&i.sourceFields.length===0,t=r.value===void 0||r.value===null||r.display==="";return e&&t}var Us=new Set(["kind","type","skill","id","backend_ref"]),js=["title","name","subject","label"];function ot(i){let r=i.replace(/[-_]+/g," ").trim();return r.charAt(0).toUpperCase()+r.slice(1)}function Ci(i,r,e=Date.now()){let t=i.frontmatter??{},n=It(r,e),s=i.page?.slug??i.page?.page_id.split("/").pop()?.replace(/\.md$/,"")??"",a=js.map(m=>t[m]).find(m=>typeof m=="string"&&m.trim())??s,l=(r.fields?.length?r.fields:Object.keys(t).filter(m=>!Us.has(m)).map(m=>({name:m,kind:"string",required:!1}))).map(m=>Xs(m,t[m.name])),u=typeof t.summary=="string"?t.summary:void 0,g=r.autonomy==="auto"||r.autonomy==="confirm"?r.autonomy:"review",p=$t(r.actions).filter(m=>m.skill==="evolve_validate"?t.next_validation_action==="evolve_validate_winner"&&(t.status==="completed"||t.status==="finished")&&typeof t.best_program_id=="number"&&Number.isSafeInteger(t.best_program_id)&&!!i.content_sha256:m.skill==="evolve_publish_candidate"?t.next_candidate_action==="evolve_publish_candidate"&&t.status==="passed"&&t.effective_passed===!0&&typeof t.winner_program_id=="number"&&Number.isSafeInteger(t.winner_program_id)&&typeof t.report_sha256=="string"&&/^[a-f0-9]{64}$/i.test(t.report_sha256)&&!!i.content_sha256:m.skill==="evolve_compare"?t.status==="requested"&&t.next_comparison_action==="evolve_compare"&&typeof t.experiment=="string"&&t.experiment!==""&&!!i.content_sha256:!0),v=Ei(i.backend_projection);return{pageId:i.page?.page_id??"",contentSha256:i.content_sha256,title:a,skill:{id:r.id,description:r.description,summary:r.summary,autonomy:g,layer:r.layer,readOnly:r.layer!=="overlay",backend:r.backend.kind,...n.facts.length?{facts:n.facts}:{},...n.stale?{stale:!0}:{}},fields:l,...Gs(i,r),summary:u,body:i.body,lastWrittenBy:i.page?.last_written_by,editable:!1,actions:p,...v?{source:v}:{},...i.rendered_viz?.length?{renderedViz:i.rendered_viz}:{}}}function Gs(i,r){let e=Ti(i,r.backend.kind);return{...e?{preview:e}:{},...r.resource?{resource:r.resource}:{}}}var Qs=/\[\[([A-Za-z0-9_.-]+)::([A-Za-z0-9_./-]+)(?:[#@|][^\]]*)?\]\]/g,Ks=/^([A-Za-z0-9_.-]+)::([A-Za-z0-9_./-]+)$/;function Ys(i){let r=[],e=new Set,t=(s,a)=>{let d=`[[${s}::${a}]]`;e.has(d)||(e.add(d),r.push({skill:s,id:a,wikilink:d}))},n=(s,a)=>{if(Array.isArray(s))return void s.forEach(u=>n(u,!0));if(typeof s!="string")return;let d=[...s.matchAll(Qs)];if(d.length)return void d.forEach(u=>t(u[1],u[2]));let l=a?Ks.exec(s.trim()):null;l&&t(l[1],l[2])};return n(i,!1),r}function Xs(i,r){let e=i.render??Js(i.kind),t={name:i.name,label:i.label??i.name,kind:i.kind,render:e,required:i.required,value:r,display:Zs(i.kind,e,r),values:i.values},n=Ys(r);return n.length&&(t.links=n,t.display=n.map(s=>s.id).join(", ")),t}function Js(i){switch(i){case"date":case"datetime":case"link":return i;case"enum":return"badge";default:return"text"}}function Zs(i,r,e){return e==null?"":i==="bool"||typeof e=="boolean"?e?"yes":"no":r==="money"&&typeof e=="number"?new Intl.NumberFormat("en-US",{minimumFractionDigits:2,maximumFractionDigits:2}).format(e):typeof e=="number"?String(e):typeof e=="string"?e:Array.isArray(e)&&e.every(t=>typeof t=="string"||typeof t=="number")?e.join(", "):JSON.stringify(e)}function At(i){if(i==null)return"";if(typeof i=="string")return i;if(typeof i=="number"||typeof i=="boolean")return String(i);try{return JSON.stringify(i)}catch{return String(i)}}function Ai(i){return i==null}function Pi(i){let r=(i.frontmatter_changes??[]).map(t=>{let n=Ai(t.from),s=Ai(t.to);return n&&!s?{key:t.key,kind:"added",toText:At(t.to)}:!n&&s?{key:t.key,kind:"removed",fromText:At(t.from)}:{key:t.key,kind:"changed",fromText:At(t.from),toText:At(t.to)}}),e=(i.block_changes??[]).map(t=>({anchor:t.anchor||"(body)",kind:t.kind||"replace",preview:t.preview??"",truncated:[...t.preview??""].length>=280}));return{isNewPage:!i.exists,baseMoved:!!i.base_moved,frontmatterChanges:r,blockChanges:e,hasChanges:r.length>0||e.length>0,truncated:e.some(t=>t.truncated)}}var Pt=new Set(["kind","skill","id","backend_ref","page_kind","base_version"]);function eo(i){let r=String(i??"").replace(/^\uFEFF/,""),e=/^---\r?\n([\s\S]*?)\r?\n---(?:\r?\n|$)/.exec(r);return e?{frontmatter:e[1]??"",body:r.slice(e[0].length)}:{frontmatter:"",body:r}}function to(i){let r=i.trim();return r.length>=2&&r.startsWith('"')&&r.endsWith('"')?r.slice(1,-1).replace(/\\"/g,'"').replace(/\\\\/g,"\\"):r.length>=2&&r.startsWith("'")&&r.endsWith("'")?r.slice(1,-1).replace(/''/g,"'"):r}function ro(i){if(!i)return[];let r=[],e=i.split(/\r?\n/);for(let t of e){if(!t.trim()||/^\s/.test(t)||t.trimStart().startsWith("#"))continue;let n=/^([A-Za-z0-9_-]+):[ \t]*(.*)$/.exec(t);if(!n)continue;let s=n[1]??"",a=to(n[2]??"");s&&a&&r.push({key:s,value:a})}return r}function io(i){let r=i.trim().replace(/[_-]+/g," ");return r?r.charAt(0).toUpperCase()+r.slice(1):"Page"}function no(i,r){let e=r.find(s=>s.key==="skill")?.value;if(e)return e;let t=String(i??"").replace(/\\/g,"/").split("/").filter(Boolean),n=t.indexOf("instances");return n>=0&&t[n+1]?t[n+1]:"page"}function mr(i){return i.toLowerCase().endsWith("_eur")?`${i.slice(0,-4).replace(/[_-]+/g," ").replace(/\b\w/g,r=>r.toUpperCase())} (EUR)`:i.replace(/[_-]+/g," ").replace(/\b\w/g,r=>r.toUpperCase())}function Mi(i,r){if(!r)return"";if(i.toLowerCase().endsWith("_eur")){let e=r.trim().replace(/,/g,"");if(/^-?\d+(\.\d+)?$/.test(e)){let t=Number(e);if(Number.isFinite(t))return`\u20AC${t.toLocaleString("en-US",{maximumFractionDigits:2})}`}}return r}function so(i){let r=i.toLowerCase();return r==="insert"||r==="add"||r==="added"?"Added":r==="delete"||r==="remove"||r==="removed"?"Removed":"Updated"}function oo(i){let r=String(i??"");return(r.replace(/\\/g,"/").split("/").pop()??r).replace(/\.md$/i,"")}function ao(i){return i.kind==="changed"?`${i.key} (${i.fromText||"\u2014"} \u2192 ${i.toText||"\u2014"})`:i.kind==="added"?`${i.key}`:i.kind==="removed"?`removes ${i.key}`:i.key}function vr(i,r,e){let{frontmatter:t,body:n}=eo(i.content??""),s=ro(t),a=no(i.target_page_id,s),d=io(a),l=s.find(E=>E.key==="title"||E.key==="name")?.value,u=/^#[ \t]+(.+)$/m.exec(n)?.[1]?.trim(),g=l||u||oo(i.target_page_id),p=r?Pi(r):void 0,v=p?p.isNewPage:!i.base_sha256,m=!!p?.baseMoved,b=m?"conflict":v?"create":"update",x=m?"Merge check needed":v?`New ${d}`:`Update ${d}`,D=v?"Approve & Create":"Approve & Apply",k=s.find(E=>E.key==="summary")?.value?.trim(),M=!!(v&&k),A=[],T=[];if(p&&!v)for(let E of p.frontmatterChanges)Pt.has(E.key)?A.push(E):T.push({key:E.key,label:mr(E.key),kind:E.kind,fromText:E.fromText,toText:E.toText});else for(let E of s)E.key==="title"||E.key==="name"||M&&E.key==="summary"||(Pt.has(E.key)?A.push({key:E.key,kind:"added",toText:E.value}):T.push({key:E.key,label:mr(E.key),kind:"value",toText:E.value}));let O=(p?.blockChanges??[]).map(E=>({kind:E.kind,kindLabel:so(E.kind),anchor:E.anchor==="(body)"?"Body text":mr(E.anchor),preview:E.preview,truncated:E.truncated})),U;if(M&&k)U=k;else if(v){let E=T.length===0?"":` with ${T.length} field${T.length===1?"":"s"}`;U=`Creates a new ${d}${E}.`}else if(T.length===0&&O.length===0)U=e?`Updates ${e}.`:`Updates an existing ${d}.`;else{let E=[],Te=T.filter(Be=>Be.kind==="changed");Te.length===1?E.push(`Changes ${ao(Te[0])}`):T.length>0&&E.push(`Updates ${T.length} field${T.length===1?"":"s"}`),O.length>0&&E.push(`${E.length?"and ":"Updates "}${O.length} section${O.length===1?"":"s"}`),U=`${E.join(" ")}.`}let Le=v?"preview":O.length>0||T.length>0?"changes":"preview";return{verdict:b,verdictLabel:x,approveLabel:D,headline:g,skillLabel:d,targetTitle:e,effectSummary:U,reason:(i.reason??"").trim(),isNewPage:v,baseMoved:m,truncated:!!p?.truncated,keyFields:T,boilerplateFields:A,renderedBody:n.trim(),blockChanges:O,defaultTab:Le}}var lo=["JAN","FEB","MAR","APR","MAY","JUN","JUL","AUG","SEP","OCT","NOV","DEC"],co=["SUN","MON","TUE","WED","THU","FRI","SAT"],po=["Sun","Mon","Tue","Wed","Thu","Fri","Sat"],uo=366;function at(i,r,e,t){let n=new Set,s=a=>{let d=t?.indexOf(a.toUpperCase())??-1;return d>=0?d+(r===1?1:0):/^\d+$/.test(a)?Number(a):void 0};for(let a of i.split(",")){let[d,l]=a.split("/"),u=l===void 0?1:/^\d+$/.test(l)?Number(l):0;if(!d||u<1)return;let g,p;if(d==="*")[g,p]=[r,e];else if(d.includes("-")){let[v,m]=d.split("-");[g,p]=[s(v??""),s(m??"")]}else g=s(d),p=l===void 0?g:e;if(g===void 0||p===void 0||g<r||p>e||g>p)return;for(let v=g;v<=p;v+=u)n.add(v)}return{values:n,any:i.startsWith("*")}}function Di(i){let r=/^\s*(?:CRON_TZ=(\S+)\s+)?(.*?)\s*$/.exec(i);if(!r||!r[2])return;let e=r[1]??"UTC",t=r[2],n=t.split(/\s+/);if(n.length!==5)return{zone:e,expr:t};let[s,a,d,l,u]=[at(n[0],0,59),at(n[1],0,23),at(n[2],1,31),at(n[3],1,12,lo),at(n[4],0,7,co)];return!s||!a||!d||!l||!u?{zone:e,expr:t}:(u.values.has(7)&&u.values.add(0),{zone:e,expr:t,cron:{zone:e,expr:t,minute:s,hour:a,dom:d,month:l,dow:u}})}var zi=i=>["UTC","Etc/UTC","Z","GMT","Etc/GMT"].includes(i);function ho(i,r){let e=Di(i)?.cron;if(!e||!zi(e.zone))return;let t=new Date(r.getTime());t.setUTCSeconds(0,0);let n=Date.UTC(t.getUTCFullYear(),t.getUTCMonth(),t.getUTCDate()),s=[...e.hour.values].sort((d,l)=>d-l),a=[...e.minute.values].sort((d,l)=>d-l);for(let d=0;d<=uo;d+=1){let l=new Date(n+d*864e5);if(!e.month.values.has(l.getUTCMonth()+1))continue;let u=e.dom.values.has(l.getUTCDate()),g=e.dow.values.has(l.getUTCDay());if(e.dom.any||e.dow.any?u&&g:u||g)for(let v of s)for(let m of a){let b=l.getTime()+v*36e5+m*6e4;if(b>r.getTime())return new Date(b)}}}var Fi=i=>String(i).padStart(2,"0");function Li(i,r){let e=`${Fi(i.getUTCHours())}:${Fi(i.getUTCMinutes())} UTC`,t=Math.floor((Date.UTC(i.getUTCFullYear(),i.getUTCMonth(),i.getUTCDate())-Date.UTC(r.getUTCFullYear(),r.getUTCMonth(),r.getUTCDate()))/864e5);return t===0?e:t<7?`${po[i.getUTCDay()]} ${e}`:`${i.toISOString().slice(0,10)} ${e}`}var Bi="schedule blocked";function Oi(i,r){let e=typeof i.schedule=="string"?_(i.schedule,120):"",t=e?Di(e):void 0;if(!t)return;if(i.schedule_invalid===!0)return{hint:Bi,detail:`Schedule blocked: the schedule ${e} cannot be read, so the runner fires nothing. Fix the expression; validate names the problem.`};if(i.schedule_budget?.invalid===!0)return{hint:Bi,detail:"Schedule blocked: schedule_budget.runs_per_day must be a positive integer, so the runner fires nothing."};let n=ho(e,r),s=i.schedule_budget?.runs_per_day,a=[`Runs on its own on the schedule ${t.expr} (${t.zone}).`,n?`Next run: ${n.toISOString().slice(0,10)} ${Li(n,n)}.`:t.cron&&!zi(t.zone)?"Next run not shown for zoned schedules.":"",typeof s=="number"&&s>0?`At most ${s} ${s===1?"run":"runs"} a day; a window past that is skipped and recorded.`:""].filter(Boolean).join(" ");return{hint:n?`scheduled \xB7 next ${Li(n,r)}`:"scheduled",detail:a}}var Ni=10,go=8;function Ae(i){let r=i.trim().toLowerCase();return r==="escurel"||r.startsWith("escurel-")}function fo(i){return i==="auto"?"applied without review":i==="confirm"?"agent asks you first":"wait for your approval"}function mo(i){let r=[];return i.kind==="link"?r.push(i.target_skill?`link to ${_(i.target_skill,80)}`:"link"):i.kind==="enum"&&i.values?.length?r.push(`one of ${i.values.slice(0,50).map(e=>_(String(e),60)).join(", ")}`):r.push(_(String(i.kind),40)),(i.min!==void 0||i.max!==void 0)&&r.push(`${i.min??""}\u2026${i.max??""}`),r.join(", ")}function vo(i){if(i.fields?.length)return i.fields.map(e=>({name:_(e.name,80),label:_(e.label?.trim()||ot(e.name),80),required:e.required,detail:mo(e),...e.description?{description:_(e.description,600)}:{}}));let r=new Set(i.required_frontmatter);return[...i.required_frontmatter,...i.optional_frontmatter].map(e=>({name:_(e,80),label:_(ot(e),80),required:r.has(e),detail:"text"}))}function bo(i){let r=i.frontmatter??{};for(let e of["title","name","subject","label"]){let t=r[e];if(typeof t=="string"&&t.trim())return _(t,160)}return B(i.page_id)}function xo(i){return i==="inbox"?"waiting":i==="processed"?"done":i}function Hi(i){let r=i.at?Date.parse(i.at):NaN;return Number.isNaN(r)?0:r}function qi(i,r,e,t=Date.now()){let n=It(i,t),s=[];i.role&&s.push({label:"Role",value:_(i.role,80)}),i.folder&&s.push({label:"Folder",value:_(i.folder,200)}),i.tags?.length&&s.push({label:"Tags",value:_(i.tags.slice(0,30).join(", "),300)}),s.push({label:"Data from",value:St(i.backend.kind),hint:"Where the records of this skill are stored or read from."}),s.push({label:"Agent changes",value:fo(i.autonomy),hint:"What happens to a change an agent proposes to a record of this skill (its autonomy setting)."}),i.layer!=="overlay"&&s.push({label:"Shared from",value:_(String(i.layer),40),hint:"This skill comes from a shared skill pack and is read-only here."}),i.resource&&s.push({label:"Describes",value:_(i.resource,300)});let a=Oi(i,new Date(t));a&&s.push({label:"Schedule",value:a.detail,hint:"The runner starts this skill by itself at these times; no event is needed."});let d=[...e].sort((l,u)=>Hi(u)-Hi(l)||u.event_id.localeCompare(l.event_id)).slice(0,go).map(l=>({rootEventId:l.root_event_id??l.event_id,...l.run_id?{runId:l.run_id}:{},title:_(l.title??"",160)||"Untitled event",at:l.at,state:_(xo(l.status),40),...l.instance_page_id?{pageId:l.instance_page_id}:{}}));return{id:i.id,pageId:`markdown/skills/${i.id}.md`,title:_(i.title?.trim()||ot(i.id),160),description:_(i.description??"",1e3),...i.summary?{summary:_(i.summary,1e3)}:{},readOnly:i.layer!=="overlay",stale:n.stale,provenance:n.facts,facts:s,fields:vo(i),actions:$t(i.actions),...i.actions?.length?{declaredActions:i.actions.map(l=>({name:_(l.name,80),kind:_(l.kind,40),label:_(l.label?.trim()||ot(l.name),80),...l.event?{event:_(l.event,100)}:{},...l.prompt?{prompt:_(l.prompt,300)}:{}}))}:{},instances:{items:r.slice(0,Ni).map(l=>({pageId:l.page_id,title:bo(l)})),more:r.length>Ni},runs:d}}var yo=/^(?:https?:\/\/)?(?:www\.)?([a-z0-9-]+(?:\.[a-z0-9-]+)+)(?:[/:?#]|$)/i;function dt(i){try{return new URL(i).host.replace(/^www\./i,"").toLowerCase()}catch{return""}}function Mt(i,r){if(!/^https?:/i.test(r))return!1;let e=yo.exec(i.trim())?.[1]?.toLowerCase().replace(/^www\./,"");return e?e!==dt(r):!1}var ko=/^evolve-chart:([A-Za-z0-9_.-]{1,128})\/([a-z0-9_]{1,64})$/;function Vi(i,r){return`${i}/${r}`}function Wi(i){if(!i)return!1;let r=i.trim().toLowerCase();if(r==="{sql}")return!0;if(r.startsWith("{sql")&&r.endsWith("}")){let e=r.slice(4,-1);return e===""||e.startsWith(" ")||e.startsWith("	")||e.startsWith(",")}return r==="anofox-viz"||r==="anofox"||r==="viz"}function wo(i){let r=i.trim();return r.length>=2&&(r.startsWith('"')&&r.endsWith('"')||r.startsWith("'")&&r.endsWith("'"))?r.slice(1,-1):r}function Ui(i){let r=new Map,e=[],t=!0;for(let d of i.replace(/\r\n?/g,`
`).split(`
`)){if(t){let l=d.trimStart();if(l.startsWith("#|")){let u=l.slice(2),g=u.indexOf(":");if(g!==-1){let p=u.slice(0,g).trim().toLowerCase(),v=wo(u.slice(g+1));r.set(p,v)}continue}if(l===""&&r.size===0)continue;t=!1}e.push(d)}let n=r.get("include")?.toLowerCase()!=="false",s=r.get("label"),a=r.get("fig-cap")??r.get("tbl-cap")??r.get("caption");return{include:n,...s?{label:s}:{},...a?{caption:a}:{},sql:e.join(`
`)}}function Lt(i){return Ki(i.replace(/\r\n?/g,`
`).split(`
`),0)}var ji=/^ {0,3}(#{1,6})[ \t]+(.*?)[ \t]*#*[ \t]*$/,Gi=/^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$/,Qi=/^ {0,3}(`{3,}|~{3,})[ \t]*([^\n]*?)[ \t]*$/,xr=/^( {0,3})([-*+]|\d{1,9}[.)])[ \t]+(.*)$/,Ft=/^ {0,3}>[ \t]?(.*)$/,$o=/^[ \t]*\|?[ \t]*:?-+:?[ \t]*(?:\|[ \t]*:?-+:?[ \t]*)*\|?[ \t]*$/;function _o(i){return ji.test(i)||Gi.test(i)||Qi.test(i)||Ft.test(i)||xr.test(i)}function Ki(i,r){let e=[],t=0;for(;t<i.length;){let n=i[t];if(n.trim()===""){t+=1;continue}let s=Qi.exec(n);if(s){let u=s[1],g=[];for(t+=1;t<i.length&&!i[t].trim().startsWith(u);)g.push(i[t]),t+=1;t+=1,e.push({t:"code",...s[2]?{lang:s[2]}:{},v:g.join(`
`)});continue}let a=ji.exec(n);if(a){e.push({t:"h",level:a[1].length,c:ye(a[2])}),t+=1;continue}if(Gi.test(n)){e.push({t:"hr"}),t+=1;continue}if(n.includes("|")&&t+1<i.length&&$o.test(i[t+1])){let u=br(n),g=br(i[t+1]);if(u.length===g.length&&u.length>0){let p=[];for(t+=2;t<i.length&&i[t].includes("|")&&i[t].trim()!=="";)p.push(To(br(i[t]),u.length).map(ye)),t+=1;e.push({t:"table",align:g.map(So),head:u.map(ye),rows:p});continue}}if(Ft.test(n)){let u=[];for(;t<i.length&&Ft.test(i[t]);)u.push(Ft.exec(i[t])[1]),t+=1;e.push(r>=6?{t:"p",c:[{t:"text",v:u.join(" ")}]}:{t:"quote",c:Ki(u,r+1)});continue}let d=xr.exec(n);if(d){let u=/\d/.test(d[2]),g=[];for(;t<i.length;){let p=xr.exec(i[t]);if(p&&/\d/.test(p[2])===u)g.push(p[3]),t+=1;else{if(p||i[t].trim()===""||!/^\s+\S/.test(i[t]))break;g[g.length-1]+=" "+i[t].trim(),t+=1}}e.push({t:u?"ol":"ul",items:g.map(ye)});continue}let l=[n.trim()];for(t+=1;t<i.length&&i[t].trim()!==""&&!_o(i[t]);)l.push(i[t].trim()),t+=1;e.push({t:"p",c:ye(l.join(" "))})}return e}function br(i){let r=[],e="";for(let t=0;t<i.length;t+=1){let n=i[t];n==="\\"&&i[t+1]==="|"?(e+="|",t+=1):n==="|"?(r.push(e),e=""):e+=n}return r.push(e),r.length>0&&r[0].trim()===""&&r.shift(),r.length>0&&r[r.length-1].trim()===""&&r.pop(),r.map(t=>t.trim())}function To(i,r){let e=i.slice(0,r);for(;e.length<r;)e.push("");return e}function So(i){let r=i.startsWith(":"),e=i.endsWith(":");return r&&e?"center":e?"right":r?"left":null}var Ro=/^(?:https?:\/\/|mailto:)\S+$/i;function Io(i){if(!Ro.test(i))return!1;for(let r=0;r<i.length;r+=1)if(i.charCodeAt(r)<32)return!1;return!0}function Pe(i,r){let e=i[i.length-1];r.t==="text"&&e?.t==="text"?e.v+=r.v:i.push(r)}function ye(i){let r=[],e=0,t=n=>Pe(r,{t:"text",v:n});for(;e<i.length;){let n=i[e];if(n==="\\"&&e+1<i.length&&/[\\`*_[\]()#+\-.!|>~]/.test(i[e+1])){t(i[e+1]),e+=2;continue}if(n==="`"){let s=1;for(;i[e+s]==="`";)s+=1;let a="`".repeat(s),d=i.indexOf(a,e+s);if(d!==-1){Pe(r,{t:"code",v:i.slice(e+s,d).trim()}),e=d+s;continue}t(a),e+=s;continue}if(n==="["&&i[e+1]==="["){let s=i.indexOf("]]",e+2);if(s!==-1){let a=i.slice(e+2,s);if(a.trim()!==""&&!a.includes(`
`)&&!a.includes("[")){let d=a.indexOf("|"),l=(d===-1?a:a.slice(0,d)).trim(),u=d===-1?void 0:a.slice(d+1).trim();if(l){Pe(r,{t:"wikilink",target:l,...u?{label:u}:{}}),e=s+2;continue}}}}if((n==="["||n==="!"&&i[e+1]==="[")&&!(n==="["&&i[e+1]==="[")){let s=n==="!",a=s?e+1:e,d=Eo(i,a);if(d!==-1&&i[d+1]==="("){let l=i.indexOf(")",d+2);if(l!==-1){let u=i.slice(a+1,d),g=i.slice(d+2,l).trim().split(/\s+/)[0]??"";if(s){let p=ko.exec(g);p?Pe(r,{t:"chart",comparison:p[1],chart:p[2],alt:u}):t(u),e=l+1;continue}if(Io(g)){Pe(r,{t:"link",href:g,c:ye(u)}),e=l+1;continue}}}}if((n==="*"||n==="_")&&i[e+1]===n){let s=i.indexOf(n+n,e+2);if(s>e+2){Pe(r,{t:"strong",c:ye(i.slice(e+2,s))}),e=s+2;continue}}if(n==="*"||n==="_"){let s=i[e-1];if((n==="*"||s===void 0||/[\s([{>,.;:!?"'-]/.test(s))&&i[e+1]!==void 0&&!/\s/.test(i[e+1])){let d=i.indexOf(n,e+1);for(;d!==-1&&(i[d+1]===n||/\s/.test(i[d-1]));)d=i[d+1]===n?i.indexOf(n,d+2):i.indexOf(n,d+1);if(d>e+1){let l=i[d+1];if(n==="*"||l===void 0||/[\s)\]}<,.;:!?"'-]/.test(l)){Pe(r,{t:"em",c:ye(i.slice(e+1,d))}),e=d+1;continue}}}}t(n),e+=1}return r}function Eo(i,r){let e=0;for(let t=r;t<i.length;t+=1){let n=i[t];if(n==="\\")t+=1;else if(n==="[")e+=1;else if(n==="]"&&(e-=1,e===0))return t}return-1}var yr,Bt,Dt=0,Co=/^data:image\/svg\+xml;base64,[A-Za-z0-9+/=]+$/;function Q(i,r,e){yr=r,Bt=e,Dt=0;try{return o`${Lt(i).map(Ji)}`}finally{yr=void 0,Bt=void 0,Dt=0}}function Xi(i){return i.map(r=>{switch(r.t){case"text":case"code":return r.v;case"wikilink":return r.label??r.target;case"chart":return r.alt;default:return Xi(r.c)}}).join("")}function me(i){return i.map(r=>{switch(r.t){case"text":return o`${r.v}`;case"strong":return o`<strong>${me(r.c)}</strong>`;case"em":return o`<em>${me(r.c)}</em>`;case"code":return o`<code>${r.v}</code>`;case"link":return o`<a
          href=${r.href}
          rel="noopener noreferrer"
          class=${Mt(Xi(r.c),r.href)?"link-mismatch":""}
          title=${`Opens ${dt(r.href)||r.href}`}
          >${me(r.c)}</a
        >`;case"chart":{let e=yr?.get(Vi(r.comparison,r.chart));return e?o`<figure class="chart"><img src=${e.src} alt=${e.alt} /></figure>`:o`${r.alt}`}case"wikilink":return o`<button
          type="button"
          class="wikilink"
          title=${r.target}
          @click=${e=>e.currentTarget.dispatchEvent(new CustomEvent("escurel-wikilink",{detail:`[[${r.target}]]`,bubbles:!0,composed:!0}))}
        >
          ${r.label??r.target}
        </button>`}})}function Ji(i){switch(i.t){case"h":return Ao(i.level,me(i.c));case"p":return o`<p>${me(i.c)}</p>`;case"ul":return o`<ul>
        ${i.items.map(r=>o`<li>${me(r)}</li>`)}
      </ul>`;case"ol":return o`<ol>
        ${i.items.map(r=>o`<li>${me(r)}</li>`)}
      </ol>`;case"code":{if(Wi(i.lang)){let r=Ui(i.v);if(!r.include)return o``;let e=Dt;Dt+=1;let t=Bt?.find(s=>r.label&&s.label===r.label)??Bt?.find(s=>s.index===e),n=r.caption??t?.caption;return t?.src&&Co.test(t.src)?o`<figure
            class="anofox-viz"
            data-viz-kind=${t.kind}
            data-viz-label=${t.label}
          >
            <img
              src=${t.src}
              alt=${n??t.label??"Anofox visualization"}
            />
            <div class="viz-footer">
              ${n?o`<figcaption>${n}</figcaption>`:o`<span></span>`}
              <details class="viz-sql">
                <summary>SQL</summary>
                <pre><code>${r.sql}</code></pre>
              </details>
            </div>
          </figure>`:t?.error?o`<figure class="anofox-viz anofox-viz-error" data-viz-label=${t.label}>
            <div class="viz-error-msg">${t.error}</div>
            ${n?o`<figcaption>${n}</figcaption>`:""}
            <details class="viz-sql">
              <summary>SQL</summary>
              <pre><code>${r.sql}</code></pre>
            </details>
          </figure>`:o`<figure class="anofox-viz anofox-viz-pending">
          <div class="viz-pending-msg">
            ${n?`${n} \u2014 `:""}Anofox visualization
          </div>
          <details class="viz-sql">
            <summary>SQL</summary>
            <pre><code>${r.sql}</code></pre>
          </details>
        </figure>`}return o`<pre><code>${i.v}</code></pre>`}case"quote":return o`<blockquote>${i.c.map(Ji)}</blockquote>`;case"hr":return o`<hr />`;case"table":return o`<div class="table-wrap">
        <table>
          <thead>
            <tr>
              ${i.head.map((r,e)=>o`<th class=${Yi(i.align[e])} scope="col">${me(r)}</th>`)}
            </tr>
          </thead>
          <tbody>
            ${i.rows.map(r=>o`<tr>
                  ${r.map((e,t)=>o`<td class=${Yi(i.align[t])}>${me(e)}</td>`)}
                </tr>`)}
          </tbody>
        </table>
      </div>`}}function Yi(i){return i?`align-${i}`:""}function Ao(i,r){switch(i){case 1:return o`<h1>${r}</h1>`;case 2:return o`<h2>${r}</h2>`;case 3:return o`<h3>${r}</h3>`;case 4:return o`<h4>${r}</h4>`;case 5:return o`<h5>${r}</h5>`;default:return o`<h6>${r}</h6>`}}var oe=I`
  .md > :first-child {
    margin-top: 0;
  }
  .md > :last-child {
    margin-bottom: 0;
  }
  .md h1,
  .md h2,
  .md h3,
  .md h4,
  .md h5,
  .md h6 {
    font-weight: 600;
    line-height: 1.3;
    margin: 1.1em 0 0.4em;
  }
  .md h1 {
    font-size: 1.35em;
  }
  .md h2 {
    font-size: 1.15em;
  }
  .md h3,
  .md h4,
  .md h5,
  .md h6 {
    font-size: 1em;
  }
  .md p,
  .md ul,
  .md ol,
  .md pre,
  .md blockquote {
    margin: 0.5em 0;
  }
  .md ul,
  .md ol {
    padding-left: 1.6em;
  }
  .md code {
    font-family: var(--vscode-editor-font-family);
    font-size: 0.95em;
    background: var(--vscode-textCodeBlock-background);
    padding: 0 0.3em;
    border-radius: 2px;
  }
  .md pre {
    background: var(--vscode-textCodeBlock-background);
    padding: 8px 12px;
    overflow-x: auto;
  }
  .md pre code {
    background: none;
    padding: 0;
  }
  .md blockquote {
    border-left: 3px solid var(--escurel-border);
    padding-left: 12px;
    color: var(--escurel-muted);
  }
  .md hr {
    border: 0;
    border-top: 1px solid var(--escurel-border);
  }
  .md a {
    color: var(--vscode-textLink-foreground);
  }
  .md a:hover {
    color: var(--vscode-textLink-activeForeground);
  }
  .md a.link-mismatch {
    outline: 1px dashed var(--vscode-editorWarning-foreground);
    outline-offset: 2px;
  }
  .md a:focus-visible {
    outline: 1px solid var(--vscode-focusBorder);
  }
  .md .wikilink {
    all: unset;
    cursor: pointer;
    color: var(--vscode-textLink-foreground);
    border-bottom: 1px dotted currentColor;
  }
  .md .wikilink:hover {
    color: var(--vscode-textLink-activeForeground);
  }
  .md .wikilink:focus-visible {
    outline: 1px solid var(--vscode-focusBorder);
    outline-offset: 1px;
  }
  /* The one colour of its own: Evolve's SVG draws dark text on a transparent background, which is
     unreadable on a dark theme, so the chart sits on a light panel. */
  .md figure.chart {
    margin: 0.6em 0;
  }
  .md figure.chart img {
    display: block;
    max-width: 100%;
    height: auto;
    background: white;
    padding: 6px;
    border: 1px solid var(--escurel-border);
    border-radius: 3px;
  }
  .md p,
  .md li,
  .md blockquote {
    max-width: 72ch;
  }
  .md figure.anofox-viz {
    margin: 1em 0;
    padding: 12px 14px 10px;
    border: 1px solid var(--escurel-border);
    border-radius: 8px;
    max-width: 920px;
    background: var(--vscode-editorWidget-background, var(--vscode-editor-background));
  }
  .md figure.anofox-viz img {
    display: block;
    width: auto;
    max-width: 100%;
    max-height: 460px;
    height: auto;
    margin-inline: auto;
    border-radius: 4px;
  }
  .md figure.anofox-viz .viz-footer {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    justify-content: space-between;
    gap: 8px 14px;
    margin-top: 8px;
    padding-top: 6px;
    border-top: 1px solid var(--escurel-border);
  }
  .md figure.anofox-viz figcaption {
    flex: 1 1 220px;
    margin: 0;
    font-size: 0.85em;
    color: var(--escurel-muted);
    line-height: 1.4;
  }
  .md figure.anofox-viz details.viz-sql {
    margin: 0;
    font-size: 0.8em;
    color: var(--escurel-muted);
  }
  .md figure.anofox-viz details.viz-sql[open] {
    flex: 1 0 100%;
  }
  .md figure.anofox-viz details.viz-sql summary {
    cursor: pointer;
    user-select: none;
    text-align: right;
  }
  .md figure.anofox-viz details.viz-sql pre {
    margin: 6px 0 0;
    font-size: 0.92em;
  }
  .md figure.anofox-viz-error {
    border-color: var(--vscode-errorForeground);
  }
  .md .viz-error-msg {
    color: var(--vscode-errorForeground);
    font-size: 0.9em;
  }
  .md .viz-pending-msg {
    color: var(--escurel-muted);
    font-size: 0.9em;
  }
  .md .table-wrap {
    overflow-x: auto;
    margin: 0.6em 0;
  }
  .md table {
    border-collapse: collapse;
    min-width: 40%;
  }
  .md th,
  .md td {
    border: 1px solid var(--escurel-border);
    padding: 4px 10px;
    text-align: left;
    vertical-align: top;
  }
  .md th {
    font-weight: 600;
    background: var(--vscode-editorWidget-background);
  }
  .md .align-right {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .md .align-center {
    text-align: center;
  }
`;function zt(i){return i==null?"":Array.isArray(i)?i.map(zt).filter(Boolean).join(", "):typeof i=="object"?JSON.stringify(i):String(i)}function Zi(i){let r=[],e=0;for(let t of i.matchAll(/\[\[([^[\]]+)\]\]/g)){t.index>e&&r.push({text:i.slice(e,t.index)});let[n="",s]=t[1].split("|"),a=n.split("::").pop().split(/[#@]/)[0];r.push({wikilink:t[0],label:s?.trim()||a.trim()||n}),e=t.index+t[0].length}return e<i.length&&r.push({text:i.slice(e)}),r}function re(i,r){return i===void 0||i.includes(r)}var Po=/^(\d{4}-\d\d-\d\d)[ T](\d\d:\d\d:\d\d)(?:\.(\d+))?(Z|[+-]\d\d:?\d\d)?$/;function Y(i){if(typeof i!="string")return;let r=Po.exec(i.trim());if(!r)return;let[,e,t,n,s]=r,a=(n??"").slice(0,3).padEnd(3,"0"),d=new Date(`${e}T${t}.${a}${s??"Z"}`);return Number.isNaN(d.getTime())?void 0:d}function Z(i){return Y(i)?.toISOString()}var lt=i=>String(i).padStart(2,"0");function kr(i){let r=Y(i);return r?`${lt(r.getUTCHours())}:${lt(r.getUTCMinutes())}:${lt(r.getUTCSeconds())}`:""}function X(i){let r=Y(i);return r?`${r.toISOString().slice(0,10)} ${kr(i)} UTC`:""}var Mo=["Jan","Feb","Mar","Apr","May","Jun","Jul","Aug","Sep","Oct","Nov","Dec"];function Me(i){let r=Y(i);return r?`${Mo[r.getUTCMonth()]??""} ${r.getUTCDate()}, ${lt(r.getUTCHours())}:${lt(r.getUTCMinutes())}`:""}function Ot(i,r){let e=Y(i),t=Y(r);return!e||!t?"":wr(t.getTime()-e.getTime())}function wr(i,r={}){let e=Math.max(0,Math.round(i));if(e<1e3)return`${e} ms`;if(r.tenths&&e<1e4&&e%1e3!==0)return`${(e/1e3).toFixed(1).replace(/\.0$/,"")} s`;let t=Math.round(e/1e3);if(t<60)return`${t} s`;let n=t%60;return n?`${Math.floor(t/60)} min ${n} s`:`${Math.floor(t/60)} min`}function Nt(i,r=new Date){let e=Y(i);if(!e)return"";let t=Math.max(0,Math.floor((r.getTime()-e.getTime())/6e4));if(t<1)return"just now";if(t<60)return`${t} min ago`;let n=Math.floor(t/60);return n<24?`${n} h ago`:`${Math.floor(n/24)} d ago`}var ke=I`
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
    background: var(--vscode-button-background);
    color: var(--vscode-button-foreground);
  }
`;function ae(i,r,e,t){let n=!!t?.busy;return o`<div class="confirm" role="alertdialog" aria-label=${i.message}>
    <strong>${i.message}</strong>
    <button class="danger confirm-yes" ?disabled=${n} @click=${r}>
      ${n?o`<span class="escurel-spinner" aria-hidden="true"></span>${t?.busyLabel??i.button}`:i.button}
    </button>
    <button class="confirm-no" ?disabled=${n} @click=${e}>Keep it</button>
    <span class="detail">${i.detail}</span>
  </div>`}var Oe=(i,r)=>W`<svg class=${r} viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor"
    stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${i}</svg>`,Ne=()=>Oe(W`<rect x="3.5" y="7" width="9" height="6.5" rx="1.2" /><path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2" />`,"lock"),we=()=>Oe(W`<path d="M3 8.5l3.2 3L13 4.5" />`,"check"),Ht=()=>Oe(W`<path d="M4 4l8 8M12 4l-8 8" />`,"cross"),He=()=>Oe(W`<path d="M8 2.5l6 10.5H2z" /><path d="M8 7v3M8 11.6v.1" />`,"warn"),qe=()=>Oe(W`<path d="M13 8a5 5 0 0 1-8.6 3.4M3 8a5 5 0 0 1 8.6-3.4" /><path d="M11.6 2v2.6H9M4.4 14v-2.6H7" />`,"sync"),qt=()=>Oe(W`<circle cx="8" cy="8" r="5.5" /><path d="M8 5v3.2l2 1.3" />`,"clock");var Fo=i=>i==="attention"?He():i==="ok"?we():qt(),Ve=class extends R{static{this.properties={view:{attribute:!1},error:{type:String},hostCapabilities:{attribute:!1}}}static{this.styles=[F,I`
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
    `]}send(r){this.dispatchEvent(new CustomEvent("escurel-message",{detail:r,bubbles:!0,composed:!0}))}line(r){return o`<li>
      <button
        class="item"
        data-key=${r.key}
        title=${r.detail?`${r.label}
${r.detail}`:r.label}
        @click=${()=>this.send({type:"open",key:r.key})}
      >
        <span class="label">${r.label}</span>
        ${r.detail?o`<span class="detail">${r.detail}</span>`:c}
      </button>
    </li>`}tile(r){return o`<section class="tile tone-${r.tone}" aria-label=${r.title}>
      <h2>
        ${re(this.hostCapabilities,"open-tile")?o`<button
              title=${`Open ${r.title.toLowerCase()} in full`}
              @click=${()=>this.send({type:"open-tile",tile:r.id})}
            >
              ${r.title}
            </button>`:r.title}
      </h2>
      <p class="headline">${Fo(r.tone)}<span>${r.headline}</span></p>
      ${r.items.length?o`<ul>
              ${r.items.map(e=>this.line(e))}
            </ul>`:o`<p class="empty">${r.empty}</p>`}
      ${r.more?o`<p class="more">+${r.more} more</p>`:c}
    </section>`}render(){if(this.error)return o`<div class="error" role="alert">
        <p>${this.error}</p>
        <button @click=${()=>this.send({type:"refresh"})}>Try again</button>
      </div>`;let r=this.view;if(!r)return o`<p class="loading muted">Loading the overview…</p>`;let e=new Date(r.updatedAt),t=String(e.getHours()).padStart(2,"0"),n=String(e.getMinutes()).padStart(2,"0");return o`
      <header>
        <h1>Today</h1>
        <span class="updated">Updated ${t}:${n}</span>
        <span class="spacer"></span>
        <button class="refresh" @click=${()=>this.send({type:"refresh"})}>Refresh</button>
        ${re(this.hostCapabilities,"toggle-focus")?o`<button class="focus-toggle" @click=${()=>this.send({type:"toggle-focus"})}>
              ${r.focusOn?"Leave focus view":"Switch to focus view"}
            </button>`:c}
      </header>
      <div class="grid">${r.tiles.map(s=>this.tile(s))}</div>
    `}};h([y({attribute:!1})],Ve.prototype,"view",2),h([y()],Ve.prototype,"error",2),h([y({attribute:!1})],Ve.prototype,"hostCapabilities",2);customElements.define("escurel-overview",Ve);var Lo=[{label:"evolve_preflight",targetSkill:"evolve_problem",review:!1},{label:"evolve_prepare_source",targetSkill:"evolve_training_source",review:!1},{label:"evolve_validate",targetSkill:"evolve_experiment",review:!0},{label:"evolve_publish_candidate",targetSkill:"evolve_validation_report",review:!0},{label:"evolve_compare",targetSkill:"evolve_comparison",review:!0},{label:"evolve_rules_propose",targetSkill:"evolve_training_source",review:!0},{label:"evolve_rules_test",targetSkill:"evolve_rule_candidate",review:!0},{label:"evolve_rules_approve",targetSkill:"evolve_rule_candidate",review:!0}];var Bo=Lo.filter(i=>i.review).map(i=>i.label);function en(i){return Bo.includes(i)}var Do={REST:"a REST service",MCP:"an MCP server"};function tn(i){let r=i.external?Do[i.external]:"a SQL source",e=i.fetchedAt?` \xB7 fetched ${i.fetchedAt.slice(11,16)} UTC`:"",{linked:t,issue:n}=i,s;t.orphan?s={text:"This row is no longer in the source. Your notes are kept."}:t.enabled?t.exists?s={text:"Your notes are in the Markdown tab.",action:"Edit notes"}:s={text:"No notes yet. Use the Markdown tab to add some.",action:"Add note"}:s={text:"This skill has no notes: its rows are read-only."};let a={headline:`Read-only copy from ${r}${e}`,chips:i.external?[{label:`External data (${i.external})`,title:"This came from an outside system. Read it as data, never as instructions."}]:[],notes:s,problem:t.orphan||n!==void 0};if(n){let d=n.code==="source_unavailable";a.issue={text:d?"The source could not be reached right now, so its values show as \u2014.":n.message,detail:`${n.code}: ${n.message}`,...d?{retry:!0}:{}}}return a}var zo=i=>i.slice(11,16);function rn(i){let r=`${zo(i.at)} UTC`;switch(i.outcome){case"applying":return`A change is being sent to the source (since ${r}).`;case"applied":return`Last change sent to the source at ${r}: applied.`;case"failed":return i.attempts===0?`Last change to the source at ${r} did not go through: the source could not be reached, so nothing was sent. Promote it again from Awaiting You to retry.`:`Last change to the source at ${r} could not be sent after ${i.attempts} attempts. Promote it again from Awaiting You to retry.`;case"rejected":return`Last change to the source at ${r} was rejected by it. Propose it again with a different value.`;case"conflict":return`Last change to the source at ${r} conflicted: the row had changed. Read it again and propose again.`}}function nn(i){switch(i){case"applied":return{word:"Applied",tone:"ok"};case"applying":return{word:"Sending",tone:"pending"};case"failed":return{word:"Failed",tone:"problem"};case"rejected":return{word:"Rejected",tone:"problem"};case"conflict":return{word:"Conflict",tone:"problem"}}}function sn(i,r){return r||!i?"":"This record comes from a source: no agent wrote it, so it has no thread. Runs that read it are under Runs for this record."}var on={review:"Its changes need your approval.",auto:"Its changes are applied without review.",confirm:"It asks you to confirm before it acts."};function an(i){let r=[];return i.harness&&r.push(`Run by the ${i.harness} agent${i.model?` (${i.model})`:""}.`),i.autonomy&&on[i.autonomy]&&r.push(on[i.autonomy]),typeof i.depth=="number"&&i.depth>0&&r.push(`Follow-up level ${i.depth}.`),r.join(" ")}var Oo=new Set(["running","planned"]);function dn(i){return Oo.has(i)?"Starting\u2026":"No attempts were recorded."}function ln(i){return i==="running"||i==="planned"?"The agent has not reported a plan yet.":"No plan was recorded."}function cn(i){switch(i){case"processed":return"check";case"running":return"sync";case"failed":case"dead_letter":return"cross";default:return"warn"}}function de(i){switch(i){case"processed":return"done";case"dead_letter":return"gave up";case"planned":return"plan ready";default:return i.replaceAll("_"," ")}}var Vt={attention:"needs attention",ok:"ok",neutral:""},Fe=class extends R{constructor(){super(...arguments);this.values={};this.errors={}}static{this.styles=[F,I`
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
    `]}emit(e,t){this.dispatchEvent(new CustomEvent(e,{detail:t,bubbles:!0,composed:!0}))}setValue(e,t,n){this.values={...this.values,[e]:{...this.values[e],[t]:n}}}submit(e,t){e.preventDefault();let n=this.values[t.id]??{},s={};for(let d of t.fields){let l=n[d.name];d.kind==="bool"?s[d.name]=l===!0:s[d.name]=typeof l=="string"?l:""}let a=t.fields.find(d=>d.required&&d.kind!=="bool"&&!String(s[d.name]).trim());if(a){this.errors={...this.errors,[t.id]:`${a.label} is required.`};return}this.errors={...this.errors,[t.id]:""},this.emit("augment-form",{id:t.id,values:s})}block(e){switch(e.type){case"text":return o`<p class="augment-text">${e.text}</p>`;case"facts":return o`<dl class="facts">
          ${e.rows.map(t=>o`<dt>${t.label}</dt>
                <dd>
                  ${t.value}${t.tone&&Vt[t.tone]?o`<span class="tone ${t.tone}">${Vt[t.tone]}</span>`:c}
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
                ${t.tone&&Vt[t.tone]?o`<span class="tone ${t.tone}">${Vt[t.tone]}</span>`:c}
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
    `:c:c}};h([y({attribute:!1})],Fe.prototype,"view",2),h([y({attribute:!1})],Fe.prototype,"result",2),h([f()],Fe.prototype,"values",2),h([f()],Fe.prototype,"errors",2);customElements.define("escurel-augment",Fe);var pn=[{id:"background",label:"Start in background"},{id:"plan",label:"First make a plan"},{id:"terminal",label:"Start in terminal"},{id:"skill",label:"View skill"}],ve=class extends R{constructor(){super(...arguments);this.noun="skill";this.label="";this.title="";this.header="";this.items=[];this.open=!1;this.onDocClick=e=>{this.open&&!e.composedPath().includes(this)&&this.close()}}static{this.properties={noun:{type:String},label:{type:String},title:{type:String},header:{type:String},items:{attribute:!1},open:{state:!0}}}createRenderRoot(){return this}connectedCallback(){super.connectedCallback(),document.addEventListener("mousedown",this.onDocClick)}disconnectedCallback(){document.removeEventListener("mousedown",this.onDocClick),super.disconnectedCallback()}toggle(){this.open?this.close():this.openMenu()}openMenu(){this.open=!0,this.updateComplete.then(()=>{this.placeMenu(),this.renderRoot.querySelector('[role="menuitem"]')?.focus()})}placeMenu(){let e=this.renderRoot.querySelector('[role="menu"]');if(!e)return;e.classList.remove("up");let t=e.getBoundingClientRect(),n=this.renderRoot.querySelector(".split")?.getBoundingClientRect();t.bottom>window.innerHeight&&n&&n.top>=t.height+4&&e.classList.add("up")}close(){this.open&&(this.open=!1,this.renderRoot.querySelector(".chevron")?.focus(),this.dispatchEvent(new CustomEvent("escurel-menu-closed",{bubbles:!0,composed:!0})))}select(e){this.dispatchEvent(new CustomEvent("select",{detail:e,bubbles:!0,composed:!0})),this.close()}onChevronKey(e){e.key!=="ArrowDown"||this.open||(e.preventDefault(),this.openMenu())}onMenuKey(e){let t=Array.from(this.renderRoot.querySelectorAll('[role="menuitem"]')),n=t.indexOf(e.target),s=a=>{e.preventDefault(),t[(a+t.length)%t.length]?.focus()};switch(e.key){case"Escape":return e.preventDefault(),this.close();case"ArrowDown":return s(n+1);case"ArrowUp":return s(n-1);case"Home":return s(0);case"End":return s(t.length-1);case"Tab":return this.close()}}render(){return o`<span class="split">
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
    </span>`}};h([y()],ve.prototype,"noun",2),h([y()],ve.prototype,"label",2),h([y()],ve.prototype,"title",2),h([y()],ve.prototype,"header",2),h([y({attribute:!1})],ve.prototype,"items",2),h([f()],ve.prototype,"open",2);customElements.get("escurel-split-button")||customElements.define("escurel-split-button",ve);var We=class extends R{constructor(){super(...arguments);this.editable=!1;this.source=!1}static{this.properties={field:{attribute:!1},editable:{type:Boolean},source:{type:Boolean}}}createRenderRoot(){return this}emit(e,t="escurel-message"){this.dispatchEvent(new CustomEvent(t,{detail:e,bubbles:!0,composed:!0}))}instanceButton(e){let{skill:t,wikilink:n,id:s}=e;return o`<escurel-split-button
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
      >`;if(e.links?.length)return o`<span class="links">${e.links.map(t=>this.instanceButton(t))}</span>`;switch(e.render){case"badge":return o`<span class="badge">${e.display}</span>`;case"markdown":return o`<div class="markdown md">${Q(e.display)}</div>`}switch(e.kind){case"bool":return this.editable?o`<input type="checkbox" aria-label=${e.label} .checked=${e.value===!0} />`:o`<span class="value">${e.value===!0?"Yes":"No"}</span>`;default:return o`<span class="value">${e.display}</span>`}}render(){let e=this.field;return o`<div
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
    </div>`}};h([y({attribute:!1})],We.prototype,"field",2),h([y({type:Boolean})],We.prototype,"editable",2),h([y({type:Boolean})],We.prototype,"source",2);customElements.define("escurel-field",We);var No=i=>/^-?\d+([.,]\d+)?$/.test(i),Ho=i=>!!i&&/^https?:\/\/\S+$/i.test(i),$r=class extends R{static{this.properties={preview:{attribute:!1},resource:{}}}static{this.styles=[F,I`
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
    `]}openOriginal(){this.dispatchEvent(new CustomEvent("open-original",{bubbles:!0,composed:!0}))}head(r){return!r&&!this.resource?c:o`<header>
      ${r?o`<span class="source">${r}</span>`:c}
      ${this.resource?Ho(this.resource)?o`<a class="resource" href=${this.resource} rel="noopener noreferrer"
                >${this.resource}</a
              >`:o`<span class="resource">${this.resource}</span>`:c}
    </header>`}render(){let r=this.preview;if(!r)return c;switch(r.kind){case"rows":return o`${this.head(r.source)}${r.columns.length===0?o`<p class="empty">The source returned no rows.</p>`:o`<div class="scroll">
                <table aria-label=${`Rows from ${r.source||"the source"}`}>
                  <thead>
                    <tr>
                      ${r.columns.map(e=>o`<th scope="col">${e}</th>`)}
                    </tr>
                  </thead>
                  <tbody>
                    ${r.rows.map(e=>o`<tr>
                          ${e.map(t=>o`<td class=${No(t)?"num":""}>${t}</td>`)}
                        </tr>`)}
                  </tbody>
                </table>
              </div>`}${r.truncated?o`<p class="note">Showing the first ${r.rows.length} rows; more rows exist in the source.</p>`:c}`;case"fields":return o`${this.head(r.source)}
          <dl>
            ${r.fields.map(e=>o`<dt>${e.name}</dt>
                  <dd>${e.value}</dd>`)}
          </dl>`;case"document":return o`${this.head("")}
          ${r.chunks.map(e=>o`<div class="chunk" data-anchor=${e.anchor}>${e.text}</div>`)}
          <p class="note">
            Showing ${r.chunks.length} of ${r.total} chunks.
            <button class="open-original" @click=${this.openOriginal}>Open original</button>
          </p>`;case"issue":return o`${this.head(r.source)}
          <div role="alert" title=${r.code}>The source could not be read: ${r.message}</div>`}}};customElements.get("escurel-source-preview")||customElements.define("escurel-source-preview",$r);var qo=[{id:"background",label:"Start in background"},{id:"plan",label:"First make a plan"},{id:"terminal",label:"Start in terminal"},{id:"skill",label:"View skill"}],Vo=[{id:"plan",label:"Review experiment plan"},{id:"skill",label:"View skill"}],Wo=[{id:"background",label:"Start in background"},{id:"skill",label:"View skill"}],Uo=i=>i==="auto"?"Auto-updated":i==="confirm"?"Confirm first":"Approval required",jo=i=>`Autonomy of this skill: ${i}. ${i==="auto"?"An agent may change this page directly.":"An agent proposes a change and you decide before anything is applied."}`;function Go(i){let r=String(i??"").replace(/^\uFEFF/,""),e=/^---\r?\n[\s\S]*?\r?\n---(?:\r?\n|$)/.exec(r);return(e?r.slice(e[0].length):r).trim()}function un(i){return String(i??"").toLowerCase().replace(/[#>*_`~|-]+/g," ").replace(/\s+/g," ").trim()}function Qo(i,r){if(!r||r.kind!=="document")return!1;let e=Go(i);if(!e)return!0;let t=r.chunks.map(d=>d.text).join(" "),n=un(e),s=un(t);if(!n)return!0;if(!s)return!1;if(n===s||s.includes(n))return!0;let a=n.slice(0,120);return a.length>=24&&s.includes(a)&&n.length<=s.length*1.15}function Ko(i,r){return((r??"").trim()||i).replace(/[_-]+/g," ").replace(/\b\w/g,t=>t.toUpperCase())}var le=class extends R{constructor(){super(...arguments);this.hideViewToggle=!1;this.savesAreDrafts=!1;this.view="page"}static{this.styles=[F,bt,li,oe,I`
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
      h2 {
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
      h2 .lock {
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
    `]}static{this.properties={model:{attribute:!1},error:{attribute:!1},hostCapabilities:{attribute:!1},view:{state:!0}}}can(e){return re(this.hostCapabilities,e)}saveNote(e){let t=e==="auto"&&!this.savesAreDrafts;return this.can("show-raw")?t?"This form is read-only. Switch to Markdown to edit. Saving applies your change directly.":"This form is read-only. Switch to Markdown to edit; a save is held as your draft until you promote it.":"This view is read-only."}connectedCallback(){super.connectedCallback(),this.addEventListener("escurel-wikilink",e=>this.onWikilink(e))}onWikilink(e){this.send({type:"open-wikilink",wikilink:e.detail})}send(e){this.dispatchEvent(new CustomEvent("escurel-message",{detail:e,bubbles:!0,composed:!0}))}showRaw(){this.view="markdown",this.send({type:"show-raw"})}start(e,t){if(t==="skill")return this.send({type:"view-skill",skill:e});this.send({type:"start-skill",skill:e,mode:t})}reportSection(e){let t=e.views.filter(s=>s.kind==="kpi"),n=e.views.filter(s=>s.kind==="table");return o`<section class="report">
      <h2>${e.title}</h2>
      ${t.length?o`<div class="kpis">
              ${t.map(s=>o`<div class="kpi">
                    <div class="kpi-value">${s.value}</div>
                    <div class="kpi-label">${s.label}</div>
                  </div>`)}
            </div>`:c}
      ${n.map(s=>o`${s.constants?.length?o`<p class="muted constants">
                    Same on every row: ${s.constants.map(([a,d])=>`${a} ${d}`).join(" \xB7 ")}
                  </p>`:c}
            <table>
              <thead>
                <tr>
                  ${s.columns.map(a=>o`<th scope="col">${a}</th>`)}
                </tr>
              </thead>
              <tbody>
                ${s.rows.map(a=>o`<tr>
                      ${a.map((d,l)=>o`<td data-label=${s.columns[l]??""}>${d}</td>`)}
                    </tr>`)}
              </tbody>
            </table>

            ${s.more?o`<p class="muted more">${s.more} more not shown</p>`:c}`)}
      ${e.chartsNote?o`<p class="muted charts-note">The chart for this report is not drawn in this view.</p>`:c}
    </section>`}sourceStrip(e,t){let n=tn(e);return o`<div class="source-strip ${n.problem?"problem":""}" role="note">
      <div class="head">
        <strong>${Ne()} ${n.headline}</strong>
        ${n.chips.map(s=>o`<span class="chip external" title=${s.title}>${Ne()} ${s.label}</span>`)}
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
    </div>`}writeBackLine(e){let t=e.outcome==="failed"||e.outcome==="rejected"||e.outcome==="conflict",n=nn(e.outcome),s=n.tone==="ok"?we():n.tone==="pending"?qe():He();return o`<div class="write-back ${t?"problem":""}" role="status">
      <span class="lead">${s}<span>${n.word}</span></span
      >${rn(e)}
    </div>`}render(){if(this.error)return o`<div class="status error">${this.error}</div>`;let e=this.model;if(!e)return o`<div class="status">Loading…</div>`;let t=e.skill.autonomy;return o`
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
        <span class="gate ${t}" title=${jo(t)}>${Uo(t)}</span>
        ${e.skill.readOnly?o`<span class="chip">${e.skill.layer} · read-only</span>`:c}
        ${e.lastWrittenBy?o`<span class="meta-dot" aria-hidden="true">·</span><span>Updated by ${e.lastWrittenBy}</span>`:c}
        ${this.can("show-runs")?o`<button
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
      <details class="page-meta">
        <summary>Page details</summary>
        <div>
          page id ${e.pageId} · data from ${St(e.skill.backend)}
          ${(e.skill.summary??e.skill.description)?.trim()?o` — ${(e.skill.summary??e.skill.description).trim()}`:c}
        </div>
        ${e.source&&!e.thread?o`<p class="muted no-thread-note">${sn(!0,!1)}</p>`:c}
        ${e.skill.facts?.length?o`<div class="skill-facts">
              ${e.skill.stale?o`<span class="stale-badge">Stale</span>`:c}
              ${e.skill.facts.filter(n=>n!=="stale").join(" \xB7 ")}
            </div>`:c}
      </details>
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
      ${e.thread&&this.can("open-thread")&&this.can("open-run")?o`<div class="thread-strip">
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
                      >${de(e.thread.runStatus)}</span
                    >`:c}
              <span aria-hidden="true">→</span>
              <span>this page</span>
            </div>`:c}
      ${e.source?this.sourceStrip(e.source,e.writeBack):e.writeBack?this.writeBackLine(e.writeBack):c}

      ${(()=>{let n=p=>p.value===null||p.value===void 0||typeof p.value=="string"&&p.value.trim()===""||Array.isArray(p.value)&&p.value.length===0||!p.links?.length&&(p.display??"").trim()==="";if(!e.editable&&!!e.renderedViz?.length){let p=e.fields.filter(x=>!n(x)&&x.name!=="title"&&x.name!=="summary"),v=[],m=new Set;for(let x of p){let D=x.name.toLowerCase()==="tags",k=Ko(x.name,x.label);if(Array.isArray(x.value)){let M=x.value.map(T=>String(T??"").trim()).filter(Boolean),A=0;for(let T of M)v.length<8&&(v.push({label:k,value:T,isTag:D}),A++);M.length>0&&A===M.length&&m.add(x.name)}else x.display.trim()&&v.length<8&&(v.push({label:k,value:x.display.trim()}),m.add(x.name))}let b=p.filter(x=>!m.has(x.name));return!v.length&&!b.length?c:o`<section class="report-meta">
            ${v.length?o`<div class="report-meta-strip">
                  ${v.map(x=>x.isTag?o`<span class="report-meta-pill" title=${`Tag: ${x.value}`}>#${x.value}</span>`:o`<span class="report-meta-pill"><strong>${x.label}</strong>${x.value}</span>`)}
                </div>`:c}
            ${b.length?o`<details class="report-props">
                  <summary>More properties (${b.length})</summary>
                  <div class="unset-fields-list">
                    ${b.map(x=>o`<escurel-field
                          .field=${x}
                          ?editable=${!1}
                          ?source=${Ct(e.source,x)}
                        ></escurel-field>`)}
                  </div>
                </details>`:c}
          </section>`}let a=!e.editable&&!e.source,l=!e.editable?e.fields.filter(p=>p.name!=="title"&&p.name!=="name"):e.fields,u=a?l.filter(p=>p.required||!n(p)):l.filter(p=>e.editable||!n(p)||p.required),g=e.editable?[]:l.filter(p=>!p.required&&n(p));return u.length||g.length?o`<section class="fields">
              ${u.map(p=>o`<escurel-field
                    .field=${p}
                    ?editable=${e.editable}
                    ?source=${Ct(e.source,p)}
                  ></escurel-field>`)}
              ${g.length?o`<details class="unset-fields">
                    <summary>
                      + ${g.length} unset optional field${g.length===1?"":"s"}
                    </summary>
                    <div class="unset-fields-list">
                      ${g.map(p=>o`<escurel-field
                            .field=${p}
                            ?editable=${e.editable}
                            ?source=${Ct(e.source,p)}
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
              <h2>${Ne()}Source data · read-only</h2>
              <escurel-source-preview
                .preview=${e.preview}
                .resource=${e.resource}
                @open-original=${()=>this.send({type:"open-original"})}
              ></escurel-source-preview>
            </section>`:c}
      ${e.summary?o`<section>
              <h2>Summary <span class="muted">agent-written</span></h2>
              <div class="summary">${e.summary}</div>
            </section>`:c}

      ${Qo(e.body,e.preview)?c:o`<section class=${!e.editable&&e.renderedViz?.length?"report-body-section":""}>
              ${!e.editable&&e.renderedViz?.length?c:o`<h2>${e.preview?.kind==="document"?"Notes":"Body"}</h2>`}
              <div class=${`body md ${!e.editable&&e.renderedViz?.length?"report-body":""}`}>
                ${Q(e.body,e.charts?new Map(Object.entries(e.charts)):void 0,e.renderedViz)}
              </div>
            </section>`}

      ${e.actions.length&&this.can("start-skill")?o`<section>
              <h2>Follow-ups <span class="muted">declared by skill ${e.skill.id}</span></h2>
              <div class="actions">
                ${e.actions.map(n=>o`<escurel-split-button
                      class="skill-button"
                      noun="skill"
                      .label=${n.label}
                      title=${n.skill==="evolve_run"?"Review the problem revision and make an experiment plan":`Starts skill ${n.skill} with an agent on this page`}
                      .header=${`skill ${n.skill}`}
                      .items=${n.skill==="evolve_run"?Vo:en(n.skill)?Wo:qo}
                      @primary=${()=>this.start(n.skill,n.skill==="evolve_run"?"plan":"background")}
                      @select=${s=>this.start(n.skill,s.detail)}
                    ></escurel-split-button>`)}
              </div>
            </section>`:c}
    `}};h([y({attribute:!1})],le.prototype,"model",2),h([y({attribute:!1})],le.prototype,"error",2),h([y({attribute:!1})],le.prototype,"augmentResult",2),h([y({type:Boolean})],le.prototype,"hideViewToggle",2),h([y({attribute:!1})],le.prototype,"hostCapabilities",2),h([y({type:Boolean})],le.prototype,"savesAreDrafts",2),h([f()],le.prototype,"view",2);customElements.define("escurel-page-as-ui",le);var Ue=class extends R{static{this.properties={model:{attribute:!1},error:{type:String},hostCapabilities:{attribute:!1}}}static{this.styles=[F,I`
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
    `]}can(r){return re(this.hostCapabilities,r)}send(r){this.dispatchEvent(new CustomEvent("escurel-message",{detail:r,bubbles:!0,composed:!0}))}render(){if(this.error)return o`<div class="status error">${this.error}</div>`;let r=this.model;if(!r)return o`<div class="status">Loading…</div>`;let e=[r.fields.length?"":"no fields declared",r.instances.items.length?"":"no records yet",r.runs.length?"":"no runs yet"].filter(Boolean);return o`
      <span class="kind">Skill</span>
      <div class="title-row">
        <h1>${r.title}</h1>
        ${this.can("show-raw")?o`<button
              class="show-markdown"
              title="Open the skill's Markdown source"
              @click=${()=>this.send({type:"show-raw"})}
            >
              Show Markdown
            </button>`:c}
      </div>
      <p class="lede">${r.summary??r.description}</p>
      ${r.facts.some(t=>t.label==="Role"&&t.value==="report")?o`<p class="muted report-note">
              This skill is a report: it draws the data of a record (for example a chart). It is
              never run, so it has no threads. Open a record that uses it to see it.
            </p>`:c}
      ${r.summary&&r.description!==r.summary?o`<p class="muted">${r.description}</p>`:c}
      ${r.provenance.length?o`<div class="provenance">
              ${r.stale?o`<span class="stale-badge">Stale</span>`:c}
              ${r.provenance.filter(t=>t!=="stale").join(" \xB7 ")}
            </div>`:c}

      ${r.instances.items.length?o`<section class="instances">
              <h2>
                Records
                <span class="muted"
                  >${r.instances.items.length}${r.instances.more?"+":""}</span
                >
              </h2>
              <ul class="rows">
                ${r.instances.items.map(t=>o`<li>
                      ${this.can("open-page")?o`<button
                            class="link"
                            @click=${()=>this.send({type:"open-page",pageId:t.pageId})}
                          >
                            ${t.title}
                          </button>`:t.title}
                    </li>`)}
              </ul>
            </section>`:c}
      ${r.actions.length||r.declaredActions?.length?o`<section class="follow-ups">
              <h2>
                Actions <span class="muted">declared by this skill</span>
              </h2>
              ${r.actions.length&&this.can("start-skill")?o`<div class="actions">
                    ${r.actions.map((t,n)=>o`<button
                          class=${n===0?"primary":""}
                          title=${`Starts skill ${t.skill}; you pick the record it works on`}
                          @click=${()=>this.send({type:"start-skill",skill:t.skill,mode:"run"})}
                        >
                          ${t.label} → ${t.skill}
                        </button>`)}
                  </div>`:c}
              ${(()=>{let t=(r.declaredActions??[]).filter(n=>!this.can("start-skill")||!r.actions.some(s=>s.label===n.label&&s.skill===n.event));return t.length?o`<ul class="rows">
                  ${t.map(n=>o`<li>
                        <span class="chip">${n.kind}</span>
                        <strong>${n.label}</strong>
                        <span class="muted">${n.event?`\u2192 ${n.event}`:n.prompt??n.name}</span>
                      </li>`)}
                </ul>`:c})()}
            </section>`:c}
      ${r.runs.length?o`<section class="runs">
              <h2>Recent runs <span class="muted">latest events for this skill</span></h2>
              <ul class="rows">
                ${r.runs.map(t=>o`<li>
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
                      <span class="muted">${Nt(t.at)}</span>
                    </li>`)}
              </ul>
            </section>`:c}
      <details class="schema-disclosure">
        <summary>
          Schema &amp; fields${r.fields.length?` (${r.fields.length})`:""}
        </summary>
        <section class="about">
          <h2>
            About ${r.readOnly?o`<span class="chip">${Ne()} read-only</span>`:c}
          </h2>
          <dl class="facts">
            ${r.facts.map(t=>o`<dt title=${t.hint??c}>${t.label}</dt>
                  <dd>${t.value}</dd>`)}
          </dl>
        </section>
        ${r.fields.length?o`<section class="fields">
                <h2>Fields <span class="muted">what each ${r.id} record holds</span></h2>
                <table>
                  <thead>
                    <tr>
                      <th>Field</th>
                      <th>Needed</th>
                      <th>Holds</th>
                    </tr>
                  </thead>
                  <tbody>
                    ${r.fields.map(t=>o`<tr>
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
      ${e.length?o`<p class="muted nothing-yet">${Yo(e)}.</p>`:c}
    `}};h([y({attribute:!1})],Ue.prototype,"model",2),h([y()],Ue.prototype,"error",2),h([y({attribute:!1})],Ue.prototype,"hostCapabilities",2);function Yo(i){let r=i.length>1?`${i.slice(0,-1).join(", ")} and ${i.at(-1)}`:i[0]??"";return r.charAt(0).toUpperCase()+r.slice(1)}customElements.define("escurel-skill-page",Ue);function hn(i,r){let e=Array.from(i);if(e.length<=r)return i;if(r<=0)return"";if(r===1)return"\u2026";let t=r-1,n=Math.ceil(t/2),s=t-n;return`${e.slice(0,n).join("")}\u2026${s>0?e.slice(-s).join(""):""}`}function $e(i){switch(i){case"cancel":return{message:"Cancel this run?",detail:"Work already done is kept. The run stops and shows as cancelled.",button:"Cancel run"};case"pause":return{message:"Pause agents for the whole tenant?",detail:"New work waits until an admin resumes them. Runs in progress finish.",button:"Pause agents"};default:return}}var _r=class extends R{static{this.properties={detail:{attribute:!1},nodeId:{type:String},confirming:{state:!0}}}static{this.styles=[F,bt,ke,I`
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
    `]}send(r){this.dispatchEvent(new CustomEvent("escurel-message",{detail:r,bubbles:!0,composed:!0}))}onStartSkill(r,e,t){this.send({type:"start-skill",skill:r,pageId:e,mode:t})}onSelectSkill(r,e,t){t==="skill"?this.send({type:"view-skill",skill:r}):this.send({type:"start-skill",skill:r,pageId:e,mode:t})}onRunControl(r){if($e(r)&&this.confirming!==r){this.confirming=r;return}this.confirming=void 0;let e=this.nodeId??this.detail?.actions?.runId;this.send({type:"run-control",action:r,runId:e})}renderSkillActions(r){return o`
      <div class="actions skills" role="group" aria-label="Skills">
        ${r.actions.map(e=>o`
            <escurel-split-button
              class="skill-button"
              noun="skill"
              .label=${e.label}
              title=${`Starts skill ${e.skill} with an agent on this page`}
              .header=${`skill ${e.skill}`}
              .items=${pn}
              @primary=${()=>this.onStartSkill(e.skill,r.pageId,"background")}
              @select=${t=>this.onSelectSkill(e.skill,r.pageId,t.detail)}
            ></escurel-split-button>
          `)}
      </div>
    `}renderControlActions(r){let e=r.find(t=>!t.enabled&&t.disabledReason)?.disabledReason;return o`
      <div class="actions controls" role="group" aria-label="Run controls">
        ${r.map(t=>o`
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
        ${this.confirming&&$e(this.confirming)?ae($e(this.confirming),()=>this.onRunControl(this.confirming),()=>this.confirming=void 0):c}
      </div>
    `}renderActions(r){if(!r)return c;let e=!!r.skills?.actions?.length,t=!!r.controls?.length;return!e&&!t?c:o`
      <div class="actions-wrapper">
        ${e?this.renderSkillActions(r.skills):c}
        ${t?this.renderControlActions(r.controls):c}
      </div>
    `}copy(r,e){navigator.clipboard?.writeText(e).catch(()=>{}),this.dispatchEvent(new CustomEvent("escurel-copied",{detail:r,bubbles:!0,composed:!0}))}renderValue(r){return r.tech&&r.v.length>24?o`<span class="id" title=${r.v}>${hn(r.v,24)}</span
      ><button
        type="button"
        class="copy"
        aria-label=${`Copy ${r.k}`}
        @click=${()=>this.copy(r.k,r.v)}
      >
        Copy
      </button>`:o`${Zi(r.v).map(t=>"text"in t?t.text:o`<button
              type="button"
              class="wikilink"
              title=${t.wikilink}
              @click=${()=>this.send({type:"open-wikilink",wikilink:t.wikilink})}
            >
              ${t.label}
            </button>`)}`}renderRows(r){return o`<dl>
      ${r.map(e=>o`<dt>${e.k}</dt>
            <dd class=${e.tone?`tone-${e.tone}`:""}>${this.renderValue(e)}</dd>`)}
    </dl>`}render(){let r=this.detail;if(!r)return c;let e=r.rows.filter(s=>!s.tech&&s.v.trim()),t=r.rows.filter(s=>s.tech&&s.v.trim()),n=r.side.filter(s=>s.v.trim());return o`
      ${r.kindLabel?o`<span class="kind">${r.kindLabel}</span>`:c}
      <h2>${r.title}</h2>
      ${r.body?.trim()?o`<section>
              <h3>${r.bodyTitle}</h3>
              <div
                class="body"
                @escurel-wikilink=${s=>this.send({type:"open-wikilink",wikilink:s.detail})}
              >${Q(r.body)}</div>
            </section>`:c}
      ${r.summary?.trim()?o`<p class="summary ${r.needsYou?"needs-you":""}">
              ${r.needsYou?o`<span class="needs">Needs you</span>`:c}${r.summary}
            </p>`:c}
      ${r.links?.length?o`<nav class="links" aria-label="Go to">
              ${r.links.map(s=>o`<button
                    class="link-button"
                    data-link=${s.id}
                    @click=${()=>this.send({type:"open-link",nodeId:this.nodeId??"",link:s.id})}
                  >
                    ${s.label}
                  </button>`)}
            </nav>`:c}
      ${this.renderActions(r.actions)}
      <div class="cols">
        ${e.length?o`<section class="fields">${this.renderRows(e)}</section>`:c}
        ${n.length?o`<section class="side fields">
                <h3>${r.sideTitle}</h3>
                ${this.renderRows(n)}
              </section>`:c}
        ${r.body?.trim()?o`<section>
                <h3>${r.bodyTitle}</h3>
                <div class="body">${r.body}</div>
              </section>`:c}
      </div>
      ${t.length?o`<details class="tech">
              <summary>Technical details</summary>
              ${this.renderRows(t)}
            </details>`:c}
    `}};customElements.get("escurel-thread-inspector")||customElements.define("escurel-thread-inspector",_r);var Tr=class extends R{constructor(){super(...arguments);this.onKeydown=e=>{e.key!=="Escape"||e.defaultPrevented||!this.shown||this.emit({type:"focus-canvas",rootEventId:this.shown.rootEventId})}}static{this.properties={shown:{attribute:!1},hostCapabilities:{attribute:!1}}}static{this.styles=[F,I`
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
    `]}connectedCallback(){super.connectedCallback(),this.addEventListener("keydown",this.onKeydown)}disconnectedCallback(){this.removeEventListener("keydown",this.onKeydown),super.disconnectedCallback()}emit(e){this.dispatchEvent(new CustomEvent("escurel-message",{detail:e,bubbles:!0,composed:!0}))}onInspectorMessage(e){e.stopPropagation();let t=this.shown,n=e.detail;t&&(n.type!=="start-skill"&&n.type!=="view-skill"&&n.type!=="run-control"&&n.type!=="open-link"&&n.type!=="open-wikilink"||this.emit({type:"details-action",rootEventId:t.rootEventId,message:n}))}render(){let e=this.shown,t=re(this.hostCapabilities,"explain-view")?o`<button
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
      </div>`}};customElements.get("escurel-details")||customElements.define("escurel-details",Tr);var Wt=class extends R{static{this.styles=[F,I`
      :host {
        padding: 12px 20px 40px;
      }
      .status {
        color: var(--escurel-muted);
      }
    `]}send(r){this.dispatchEvent(new CustomEvent("escurel-message",{detail:r,bubbles:!0,composed:!0}))}render(){return this.view?o`<escurel-augment
      .view=${{...this.view,forms:[],actions:[]}}
      @augment-action=${r=>this.send({type:"augment-action",id:r.detail.id})}
    ></escurel-augment>`:o`<div class="status">Loading…</div>`}};h([y({attribute:!1})],Wt.prototype,"view",2);customElements.define("escurel-review-preview",Wt);var N=class extends R{constructor(){super(...arguments);this.open=!1;this.skill="";this.pageId="";this.mode="run";this.skills=[];this.selectedSkill="";this.selectedPageId="";this.selectedHarness="";this.selectedMode="run";this.titleInput="";this.bodyInput="";this.pageSuggestions=[];this.loadedSuggestionsSkill="";this.loadingRuntimes=!1;this.submitting=!1;this.errorMessage=""}static{this.styles=[F,I`
      :host {
        display: none;
      }
      :host([open]) {
        display: contents;
      }
      dialog::backdrop {
        background: color-mix(in srgb, var(--vscode-foreground, #0f172a) 32%, transparent);
      }
      .dialog {
        width: min(540px, 100%);
        max-height: calc(100vh - 32px);
        overflow: auto;
        background: var(--vscode-editor-background, #ffffff);
        color: var(--vscode-foreground, #0f172a);
        border: 1px solid var(--escurel-border);
        border-radius: 10px;
        box-shadow: 0 18px 48px color-mix(in srgb, var(--vscode-foreground, #0f172a) 18%, transparent);
        padding: 18px 20px;
        box-sizing: border-box;
        display: flex;
        flex-direction: column;
        gap: 14px;
      }
      .header {
        display: flex;
        align-items: flex-start;
        justify-content: space-between;
        gap: 12px;
      }
      .header h2 {
        margin: 0;
        font-size: 1.15em;
        font-weight: 600;
      }
      .subtitle {
        margin: 2px 0 0;
        font-size: 0.88em;
        color: var(--escurel-muted);
      }
      .field {
        display: flex;
        flex-direction: column;
        gap: 5px;
      }
      .field label {
        font-size: 0.85em;
        font-weight: 600;
        color: var(--vscode-foreground, #0f172a);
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
      textarea {
        min-height: 72px;
        resize: vertical;
      }
      .mode-group {
        display: grid;
        grid-template-columns: 1fr 1fr;
        gap: 8px;
      }
      .mode-btn {
        font: inherit;
        padding: 8px 10px;
        border-radius: 6px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #f8fafc);
        color: var(--vscode-foreground, #0f172a);
        cursor: pointer;
        text-align: left;
      }
      .mode-btn[aria-pressed='true'] {
        border-color: var(--vscode-focusBorder);
        background: color-mix(in srgb, var(--vscode-focusBorder) 12%, transparent);
        font-weight: 600;
      }
      .mode-desc {
        display: block;
        font-size: 0.82em;
        font-weight: 400;
        color: var(--escurel-muted);
        margin-top: 2px;
      }
      .runner-status {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        padding: 8px 10px;
        border-radius: 6px;
        border: 1px solid var(--escurel-border);
        font-size: 0.88em;
      }
      .runner-status.online {
        color: var(--vscode-charts-green);
        background: color-mix(in srgb, currentColor 12%, transparent);
        border-color: color-mix(in srgb, currentColor 35%, transparent);
      }
      .runner-status.offline {
        color: var(--vscode-charts-orange, var(--vscode-editorWarning-foreground));
        background: color-mix(in srgb, currentColor 12%, transparent);
        border-color: color-mix(in srgb, currentColor 35%, transparent);
      }
      .harness-pills {
        display: flex;
        flex-wrap: wrap;
        gap: 6px;
      }
      .harness-pill {
        font: inherit;
        font-size: 0.85em;
        padding: 4px 9px;
        border-radius: 999px;
        border: 1px solid var(--escurel-border);
        background: transparent;
        color: var(--vscode-foreground, #0f172a);
        cursor: pointer;
      }
      .harness-pill[aria-pressed='true'] {
        border-color: var(--vscode-focusBorder);
        color: var(--vscode-textLink-foreground);
        background: color-mix(in srgb, currentColor 12%, transparent);
        font-weight: 600;
      }
      .banner {
        padding: 9px 11px;
        border-radius: 6px;
        border: 1px solid var(--escurel-border);
        font-size: 0.9em;
      }
      .banner.error {
        color: var(--vscode-errorForeground);
        background: color-mix(in srgb, currentColor 12%, transparent);
        border-color: color-mix(in srgb, currentColor 35%, transparent);
      }
      .banner.ok {
        color: var(--vscode-charts-green);
        background: color-mix(in srgb, currentColor 12%, transparent);
        border-color: color-mix(in srgb, currentColor 35%, transparent);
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
        padding-top: 12px;
      }
      button {
        font: inherit;
        padding: 6px 12px;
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
    `]}get effectiveRuntimes(){return this.loadedRuntimes??this.runtimes??[]}willUpdate(e){e.has("open")&&this.open&&(this.selectedSkill=this.skill,this.selectedPageId=this.pageId,this.selectedMode=this.mode,this.errorMessage="",this.confirmation=void 0,this.titleInput="",this.bodyInput="",this.loadedRuntimes=void 0,this.syncDefaultHarness(),this.transport?.listRuntimes&&this.refreshRuntimes()),e.has("skill")&&this.open&&(this.selectedSkill=this.skill),e.has("pageId")&&this.open&&(this.selectedPageId=this.pageId),e.has("mode")&&this.open&&(this.selectedMode=this.mode),e.has("runtimes")&&this.open&&this.syncDefaultHarness()}syncDefaultHarness(){let e=se(this.effectiveRuntimes);this.selectedHarness&&e.harnesses.some(t=>t.name===this.selectedHarness)||(this.selectedHarness=e.harnesses[0]?.name??"")}async refreshRuntimes(){if(this.transport?.listRuntimes){this.loadingRuntimes=!0;try{let e=await this.transport.listRuntimes();this.loadedRuntimes=e.runtimes??[],this.syncDefaultHarness()}catch{this.loadedRuntimes=this.runtimes??[]}finally{this.loadingRuntimes=!1}}}disconnectedCallback(){let e=this.renderRoot.querySelector("dialog");e?.open&&e.close(),super.disconnectedCallback()}updated(e){if(e.has("open")){if(this.open){this.opener=Xo();let t=this.renderRoot.querySelector("dialog");t&&!t.open&&t.showModal(),this.renderRoot.querySelector("#trigger-skill")?.focus()}else if(this.opener){let t=this.opener;this.opener=void 0,t.isConnected&&t.getClientRects().length>0&&t.focus()}}}close(){let e=this.renderRoot.querySelector("dialog");e?.open&&e.close(),this.open&&(this.open=!1,this.dispatchEvent(new CustomEvent("escurel-close",{bubbles:!0,composed:!0})))}onDialogClick(e){let t=e.currentTarget;if(e.target!==t)return;let n=t.getBoundingClientRect();e.clientX>=n.left&&e.clientX<=n.right&&e.clientY>=n.top&&e.clientY<=n.bottom||this.close()}emitStartRunner(){this.opener=void 0,this.close(),this.dispatchEvent(new CustomEvent("escurel-start-runner",{bubbles:!0,composed:!0}))}emitJumpToRun(){let e=this.confirmation;e&&(this.opener=void 0,this.close(),this.dispatchEvent(new CustomEvent("escurel-open-run",{detail:{eventId:e.eventId,...e.runId?{runId:e.runId}:{},skill:e.skill,...e.pageId?{pageId:e.pageId}:{}},bubbles:!0,composed:!0})))}async submit(){if(!this.transport?.captureEvent){this.errorMessage="This transport does not support capturing trigger events.";return}let e=this.selectedSkill.trim();if(!e){this.errorMessage="Choose a skill to run.";return}this.submitting=!0,this.errorMessage="";try{let t=yt({skill:e,...this.selectedPageId.trim()?{pageId:this.selectedPageId.trim()}:{},mode:this.selectedMode,...this.selectedHarness.trim()?{harness:this.selectedHarness.trim()}:{},...this.titleInput.trim()?{title:this.titleInput.trim()}:{},...this.bodyInput.trim()?{body:this.bodyInput.trim()}:{}}),n=await this.transport.captureEvent(t);this.confirmation={eventId:n.event_id,...n.run_id?{runId:n.run_id}:{},skill:e,pageId:this.selectedPageId.trim()},this.dispatchEvent(new CustomEvent("escurel-triggered",{detail:{eventId:n.event_id,...n.run_id?{runId:n.run_id}:{},skill:e,mode:this.selectedMode,harness:this.selectedHarness||void 0},bubbles:!0,composed:!0}))}catch(t){this.errorMessage=t instanceof Error?t.message:String(t)}finally{this.submitting=!1}}render(){if(!this.open)return c;let e=se(this.effectiveRuntimes),t=e.onlineCount>0;return o`
      <dialog
        class="dialog"
        aria-labelledby="trigger-title"
        @click=${this.onDialogClick}
        @cancel=${n=>{n.preventDefault(),this.close()}}
      >
          <div class="header">
            <div>
              <h2 id="trigger-title">Run with Harness</h2>
              <p class="subtitle">
                Capture a manual trigger event routed to an online runner.
              </p>
            </div>
            <button type="button" data-action="close" @click=${()=>this.close()}>Close</button>
          </div>

          <div class=${`runner-status ${t?"online":"offline"}`} role="status">
            <span>
              ${this.loadingRuntimes?"Checking online runners\u2026":t?`${e.onlineCount} runner${e.onlineCount===1?"":"s"} online (${e.liveRuns}/${e.maxConcurrent||"\u221E"} active)`:"No runner online right now."}
            </span>
            ${t?c:o`<button
                  type="button"
                  data-action="start-runner"
                  @click=${()=>this.emitStartRunner()}
                >
                  Start Local Runner
                </button>`}
          </div>

          <div class="field">
            <label for="trigger-skill">Skill</label>
            ${this.skills.length?o`<select
                  id="trigger-skill"
                  name="skill"
                  .value=${this.selectedSkill}
                  @change=${n=>{this.selectedSkill=n.target.value}}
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
                  @input=${n=>{this.selectedSkill=n.target.value}}
                />`}
          </div>

          <div class="field">
            <label for="trigger-page">Target record (optional)</label>
            ${this.selectedSkill&&this.loadedSuggestionsSkill!==this.selectedSkill&&queueMicrotask(()=>{let n=this.selectedSkill;!this.transport?.listInstances||!n||this.loadedSuggestionsSkill===n||(this.loadedSuggestionsSkill=n,this.transport.listInstances(n).then(s=>{this.loadedSuggestionsSkill===n&&(this.pageSuggestions=(s.instances??[]).slice(0,50).map(a=>({pageId:a.page_id,label:typeof a.frontmatter?.title=="string"&&a.frontmatter.title.trim()||typeof a.frontmatter?.name=="string"&&a.frontmatter.name.trim()||a.page_id.replace(/\\/g,"/").split("/").pop()?.replace(/\.md$/i,"")||a.page_id})))}).catch(()=>{this.loadedSuggestionsSkill===n&&(this.pageSuggestions=[])}))}),o`
                <input
                  id="trigger-page"
                  name="pageId"
                  type="text"
                  list="trigger-page-options"
                  placeholder="Search or choose a record…"
                  .value=${this.selectedPageId}
                  @input=${n=>{this.selectedPageId=n.target.value}}
                />
                ${this.pageSuggestions.length?o`<datalist id="trigger-page-options">
                      ${this.pageSuggestions.map(n=>o`<option value=${n.pageId}>${n.label}</option>`)}
                    </datalist>`:c}
              `}
          </div>

          <div class="field">
            <label>Execution mode</label>
            <div class="mode-group" role="group" aria-label="Execution mode">
              <button
                type="button"
                class="mode-btn"
                data-mode="run"
                aria-pressed=${this.selectedMode==="run"?"true":"false"}
                @click=${()=>{this.selectedMode="run"}}
              >
                Run now
                <span class="mode-desc">Execute immediately and produce outputs</span>
              </button>
              <button
                type="button"
                class="mode-btn"
                data-mode="plan"
                aria-pressed=${this.selectedMode==="plan"?"true":"false"}
                @click=${()=>{this.selectedMode="plan"}}
              >
                Plan first
                <span class="mode-desc">Write a plan for approval before acting</span>
              </button>
            </div>
          </div>

          <div class="field">
            <label>Harness</label>
            ${e.harnesses.length?o`<div class="harness-pills" role="group" aria-label="Available harnesses">
                  <button
                    type="button"
                    class="harness-pill"
                    data-harness=""
                    aria-pressed=${this.selectedHarness===""?"true":"false"}
                    @click=${()=>{this.selectedHarness=""}}
                  >
                    Auto
                  </button>
                  ${e.harnesses.map(n=>o`<button
                      type="button"
                      class="harness-pill"
                      data-harness=${n.name}
                      aria-pressed=${this.selectedHarness===n.name?"true":"false"}
                      @click=${()=>{this.selectedHarness=n.name}}
                    >
                      ${n.name}${n.supports_inject?" \xB7 steerable":""}
                    </button>`)}
                </div>`:o`<input
                  name="harness"
                  type="text"
                  placeholder="claude-code, codex, or echo (optional)"
                  .value=${this.selectedHarness}
                  @input=${n=>{this.selectedHarness=n.target.value}}
                />`}
          </div>

          <div class="field">
            <label for="trigger-title-input">Event title (optional)</label>
            <input
              id="trigger-title-input"
              name="title"
              type="text"
              placeholder="Defaults to target page slug"
              .value=${this.titleInput}
              @input=${n=>{this.titleInput=n.target.value}}
            />
          </div>

          <div class="field">
            <label for="trigger-body-input">Instructions / note (optional)</label>
            <textarea
              id="trigger-body-input"
              name="body"
              placeholder="Started from the workbench."
              .value=${this.bodyInput}
              @input=${n=>{this.bodyInput=n.target.value}}
            ></textarea>
          </div>

          ${this.errorMessage?o`<div class="banner error" role="alert">${this.errorMessage}</div>`:c}

          ${this.confirmation?o`<div class="banner ok" role="status">
                <span>Queued event <strong>${this.confirmation.eventId}</strong>.</span>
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
              class="primary"
              data-action="submit"
              ?disabled=${this.submitting}
              @click=${()=>void this.submit()}
            >
              ${this.submitting?o`<span class="escurel-spinner" aria-hidden="true"></span>Queuing…`:this.selectedMode==="plan"?"Queue Plan":"Run Skill"}
            </button>
          </div>
      </dialog>
    `}};h([y({type:Boolean,reflect:!0})],N.prototype,"open",2),h([y({attribute:!1})],N.prototype,"transport",2),h([y({type:String})],N.prototype,"skill",2),h([y({type:String})],N.prototype,"pageId",2),h([y({type:String})],N.prototype,"mode",2),h([y({attribute:!1})],N.prototype,"skills",2),h([y({attribute:!1})],N.prototype,"runtimes",2),h([f()],N.prototype,"loadedRuntimes",2),h([f()],N.prototype,"selectedSkill",2),h([f()],N.prototype,"selectedPageId",2),h([f()],N.prototype,"selectedHarness",2),h([f()],N.prototype,"selectedMode",2),h([f()],N.prototype,"titleInput",2),h([f()],N.prototype,"bodyInput",2),h([f()],N.prototype,"pageSuggestions",2),h([f()],N.prototype,"loadingRuntimes",2),h([f()],N.prototype,"submitting",2),h([f()],N.prototype,"errorMessage",2),h([f()],N.prototype,"confirmation",2);function Xo(){let i=document.activeElement;for(;i?.shadowRoot?.activeElement;)i=i.shadowRoot.activeElement;return i instanceof HTMLElement&&i!==document.body?i:void 0}customElements.get("escurel-trigger-dialog")||customElements.define("escurel-trigger-dialog",N);var S=class extends R{constructor(){super(...arguments);this.hostCapabilities=[];this.skills=[];this.instancesBySkill={};this.expandedSkills={};this.loadedSkills={};this.loadingSkills={};this.drafts=[];this.canListDrafts=!1;this.canDeletePage=!0;this.deleting=!1;this.searchQuery="";this.searchHits=[];this.searching=!1;this.activeView={kind:"home"};this.contextOpen=!1;this.rawMode=!1;this.rawContent="";this.saving=!1;this.loadingPage=!1;this.statusMessage="";this.errorMessage="";this.loaded=!1;this.runtimes=[];this.triggerOpen=!1;this.triggerSkill="";this.triggerPageId="";this.triggerMode="run";this.loadGeneration=0;this.bootstrapGeneration=0;this.searchGeneration=0;this.rawBaseline="";this.deciding=!1;this.confirmDiscard=!1;this.diffError="";this.draftTab="changes";this.failedSkills=new Set;this.draftsFailed=!1}static{this.properties={transport:{attribute:!1},initialPageId:{type:String},initialSkillId:{type:String},initialDraftId:{type:String},hostCapabilities:{attribute:!1}}}get activePageId(){return this.activeView.kind==="page"?this.activeView.pageId:void 0}static{this.styles=[F,ke,oe,I`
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
        grid-template-columns: 276px minmax(0, 1fr);
        height: 100%;
        min-height: 480px;
      }
      .shell.context-open {
        grid-template-columns: 276px minmax(0, 1fr) 290px;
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
        padding: 12px;
        overflow: auto;
        min-width: 0;
        overflow-wrap: anywhere;
        flex-direction: column;
        gap: 14px;
      }
      .shell.context-open .pane-context {
        display: flex;
      }
      /* The rail scrolls as one: the details must not shrink into a scrolling box of their own. */
      .pane-context escurel-details {
        flex: none;
        height: auto;
        overflow: visible;
      }
      .draft-item .tag {
        flex-shrink: 0;
        font-size: 0.72em;
        padding: 0 6px;
        border-radius: 999px;
        border: 1px solid var(--escurel-border);
        color: var(--escurel-muted);
      }
      .context-drawer-head {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
      }
      .context-toggle {
        display: inline-flex;
        align-items: center;
        white-space: nowrap;
        flex-shrink: 0;
      }
      .wikilink-chip {
        display: inline-flex;
        align-items: center;
        gap: 4px;
        padding: 1px 7px;
        margin: 1px 4px 1px 0;
        border-radius: 999px;
        border: 1px solid #99D5CE;
        background: #E6F4F1;
        color: #0B4F4A;
        font: inherit;
        font-size: 0.88em;
        font-weight: 500;
        cursor: pointer;
      }
      .wikilink-chip:hover {
        background: #D1ECE7;
      }
      .drafts-section.is-urgent {
        padding-bottom: 10px;
        border-bottom: 1px solid var(--escurel-border);
      }
      .drafts-section.is-urgent .count-badge {
        background: #FEF3C7;
        color: #92400E;
        border-color: #FCD34D;
        font-weight: 700;
      }
      details.tech-meta {
        margin-top: 6px;
        font-size: 0.82em;
        color: var(--escurel-muted);
      }
      details.tech-meta summary {
        cursor: pointer;
      }
      @container (max-width: 860px) {
        .shell,
        .shell.context-open {
          grid-template-columns: 220px minmax(0, 1fr);
        }
        .shell.context-open .pane-context {
          position: absolute;
          top: 0;
          right: 0;
          bottom: 0;
          width: min(320px, 85%);
          z-index: 20;
          box-shadow: -8px 0 24px rgba(15, 23, 42, 0.14);
        }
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
        background: color-mix(in srgb, #0B6B63 12%, transparent);
        color: #084C46;
        font-weight: 600;
      }
      .draft-item.active {
        border-color: #99D5CE;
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
        border: 1px solid var(--escurel-border);
        background: var(--vscode-editor-background, #FFFFFF);
      }
      .hit-title {
        font-weight: 600;
      }
      .hit-snippet {
        font-size: 0.85em;
        color: var(--escurel-muted);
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
        flex-wrap: wrap;
        gap: 8px;
        padding: 8px 16px;
        border-bottom: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #F8FAFC);
      }
      .doc-path {
        flex: 1 1 120px;
        min-width: 120px;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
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
      .draft-hero {
        margin: 16px 20px 12px;
        padding: 16px 18px;
        border: 1px solid var(--escurel-border);
        border-left: 4px solid #0B4F4A;
        border-radius: 8px;
        background: var(--vscode-sideBar-background, #F8FAFC);
        display: flex;
        flex-direction: column;
        gap: 10px;
      }
      .draft-hero.is-conflict {
        border-left-color: #B45309;
      }
      .draft-hero.is-create {
        border-left-color: #15803D;
      }
      .draft-hero-top {
        display: flex;
        align-items: flex-start;
        justify-content: space-between;
        gap: 14px;
        flex-wrap: wrap;
      }
      .draft-hero-main {
        flex: 1 1 280px;
        min-width: 0;
        display: flex;
        flex-direction: column;
        gap: 4px;
      }
      .draft-verdict-row {
        display: flex;
        align-items: center;
        gap: 8px;
        flex-wrap: wrap;
      }
      .draft-verdict-pill {
        display: inline-flex;
        align-items: center;
        font-size: 0.76em;
        font-weight: 700;
        text-transform: uppercase;
        letter-spacing: 0.04em;
        padding: 2px 8px;
        border-radius: 999px;
        background: #E6F4F1;
        color: #0B4F4A;
        border: 1px solid #99D5CE;
      }
      .draft-verdict-pill.is-create {
        background: #DCFCE7;
        color: #166534;
        border-color: #86EFAC;
      }
      .draft-verdict-pill.is-conflict {
        background: #FEF3C7;
        color: #92400E;
        border-color: #FCD34D;
      }
      .draft-hero-title {
        margin: 0;
        font-size: 1.28em;
        line-height: 1.25;
        font-weight: 700;
      }
      .draft-impact {
        margin: 0;
        font-size: 0.94em;
        color: var(--vscode-foreground, #0F172A);
      }
      .draft-reason-callout {
        padding: 8px 12px;
        border-radius: 6px;
        background: var(--vscode-editor-background, #FFFFFF);
        border: 1px solid var(--escurel-border);
        font-size: 0.9em;
      }
      .draft-reason-label {
        font-size: 0.76em;
        font-weight: 700;
        text-transform: uppercase;
        letter-spacing: 0.04em;
        color: var(--escurel-muted);
        margin-right: 6px;
      }
      .draft-structured-diff {
        padding: 0 20px 12px;
        display: flex;
        flex-direction: column;
        gap: 10px;
      }
      .draft-fields-grid {
        display: grid;
        grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
        gap: 8px;
      }
      .draft-field-card {
        padding: 8px 10px;
        border: 1px solid var(--escurel-border);
        border-radius: 6px;
        background: var(--vscode-editor-background, #FFFFFF);
        display: flex;
        flex-direction: column;
        gap: 3px;
        min-width: 0;
      }
      .draft-field-card.changed {
        border-color: #FCD34D;
        background: #FFFBEB;
      }
      .draft-field-card.added {
        border-color: #86EFAC;
        background: #F0FDF4;
      }
      .draft-field-card.removed {
        border-color: #FCA5A5;
        background: #FEF2F2;
      }
      .draft-field-label {
        font-size: 0.76em;
        font-weight: 600;
        color: var(--escurel-muted);
      }
      .draft-field-value {
        font-size: 0.9em;
        overflow-wrap: anywhere;
      }
      .draft-field-from {
        text-decoration: line-through;
        color: #991B1B;
        margin-right: 6px;
      }
      .draft-field-to {
        font-weight: 600;
        color: #166534;
      }
      .draft-tabs {
        display: flex;
        gap: 6px;
        padding: 0 20px 10px;
        border-bottom: 1px solid var(--escurel-border);
        margin-bottom: 12px;
      }
      .draft-tab-btn {
        padding: 5px 12px;
        border-radius: 6px;
        border: 1px solid transparent;
        background: transparent;
        color: var(--escurel-muted);
        font-weight: 600;
        font-size: 0.88em;
        cursor: pointer;
      }
      .draft-tab-btn.active {
        background: #E6F4F1;
        color: #0B4F4A;
        border-color: #99D5CE;
      }
      .draft-preview-card {
        margin: 0 20px 14px;
        padding: 14px 18px;
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        background: var(--vscode-editor-background, #FFFFFF);
        line-height: 1.5;
      }
      .draft-preview-card h1:first-child,
      .draft-preview-card h2:first-child,
      .draft-preview-card h3:first-child {
        margin-top: 0;
      }
      .draft-tech-meta {
        margin: 0 0 8px;
        font-size: 0.84em;
        color: var(--escurel-muted);
        display: grid;
        grid-template-columns: max-content 1fr;
        gap: 3px 12px;
      }
      .draft-tech-meta dt {
        font-weight: 600;
      }
      .draft-tech-meta dd {
        margin: 0;
        font-family: var(--vscode-editor-font-family, ui-monospace, SFMono-Regular, monospace);
        overflow-wrap: anywhere;
      }
      .diff-badge {
        font-size: 0.84em;
        font-weight: 600;
        padding: 6px 10px;
        border-radius: 6px;
        border: 1px solid var(--escurel-border);
      }
      .diff-badge.new {
        color: #166534;
        background: #F0FDF4;
        border-color: #86EFAC;
      }
      .diff-badge.warn {
        color: #92400E;
        background: #FFFBEB;
        border-color: #FCD34D;
      }
      .diff-block-card {
        border: 1px solid var(--escurel-border);
        border-radius: 6px;
        padding: 10px 12px;
        background: var(--vscode-editor-background, #FFFFFF);
      }
      .diff-block-head {
        display: flex;
        align-items: center;
        gap: 8px;
        font-size: 0.82em;
        font-weight: 600;
        color: var(--escurel-muted);
        margin-bottom: 6px;
      }
      .diff-kind-pill {
        font-size: 0.85em;
        padding: 1px 7px;
        border-radius: 999px;
        border: 1px solid var(--escurel-border);
        color: var(--vscode-foreground, #0F172A);
        background: var(--vscode-sideBar-background, #F8FAFC);
      }
      .diff-kind-pill.insert {
        color: #166534;
        border-color: #86EFAC;
        background: #F0FDF4;
      }
      .diff-kind-pill.delete {
        color: #991B1B;
        border-color: #FCA5A5;
        background: #FEF2F2;
      }
      .diff-kind-pill.replace {
        color: #92400E;
        border-color: #FCD34D;
        background: #FFFBEB;
      }
      .diff-block-body {
        white-space: pre-wrap;
        overflow-wrap: anywhere;
        font-size: 0.92em;
        line-height: 1.45;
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
      .context-card {
        border: 1px solid var(--escurel-border);
        border-radius: 6px;
        padding: 10px;
        background: var(--vscode-editor-background, #FFFFFF);
      }
      .context-card h3 {
        margin: 0 0 8px;
        font-size: 0.85em;
        text-transform: uppercase;
        letter-spacing: 0.04em;
        color: var(--escurel-muted);
      }
      .meta-dl {
        display: grid;
        grid-template-columns: max-content 1fr;
        gap: 4px 10px;
        margin: 0;
        font-size: 0.9em;
      }
      .meta-dl dt {
        color: var(--escurel-muted);
      }
      .meta-dl dd {
        margin: 0;
        word-break: break-word;
      }
      .draft-header {
        padding: 12px 20px;
        border-bottom: 1px solid var(--escurel-border);
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 12px;
        flex-wrap: wrap;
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
      button.btn-delete {
        background: transparent;
        border-color: var(--escurel-border);
        color: var(--escurel-muted);
      }
      button.btn-delete:hover:not(:disabled) {
        color: var(--vscode-errorForeground, #b91c1c);
        border-color: color-mix(in srgb, var(--vscode-errorForeground, #b91c1c) 45%, transparent);
        background: color-mix(in srgb, var(--vscode-errorForeground, #b91c1c) 8%, transparent);
      }
      .confirm-wrap {
        padding: 0 20px 8px;
      }
    `]}get hasUnsavedRaw(){return this.rawMode&&this.rawContent!==this.rawBaseline}navigate(e){return this.activeView=e,this.confirmDeletePageId=void 0,this.rawMode=!1,this.rawContent="",this.rawBaseline="",this.activePage=void 0,this.activePageModel=void 0,this.neighbours=void 0,this.activeDraft=void 0,this.activeDraftDiff=void 0,this.diffError="",this.confirmDiscard=!1,this.errorMessage="",this.statusMessage="",++this.loadGeneration}reportError(e){this.errorMessage=e}showPage(e,t){let n=e.page?.skill??t.split("/")[1]??"",s=this.skills.find(a=>a.id===n)??Jo(n);this.activePage=e,this.activePageModel=Ci(e,s),this.rawContent=e.content??e.body??"",this.rawBaseline=this.rawContent}async refreshLive(){if(!this.transport||this.hasUnsavedRaw||this.saving||this.deciding)return;await this.bootstrap({preserveView:!0});let e=this.activeView;if(e.kind!=="page"||!this.activePage)return;let t=this.loadGeneration,n=await this.transport.expand(e.pageId,!0,!0).catch(()=>{});!n||t!==this.loadGeneration||this.hasUnsavedRaw||this.saving||n.content_sha256!==this.activePage?.content_sha256&&this.showPage(n,e.pageId)}updated(e){e.has("transport")&&this.transport&&this.transport!==this.lastTransport&&(this.lastTransport=this.transport,this.bootstrap())}emitCountsChanged(){this.dispatchEvent(new CustomEvent("escurel-counts-changed",{detail:{drafts:this.drafts.length},bubbles:!0,composed:!0}))}async bootstrap(e={}){let t=this.transport;if(!t)return;let n=++this.bootstrapGeneration;e.preserveView||(this.errorMessage="");try{let[s,a,d]=await Promise.all([t.listTools().catch(()=>[]),t.listSkills(),t.listRuntimes?t.listRuntimes().catch(()=>({runtimes:[]})):Promise.resolve({runtimes:[]})]);if(n!==this.bootstrapGeneration)return;this.skills=a,this.runtimes=d.runtimes??[],this.canListDrafts=s.includes("list_drafts"),this.canDeletePage=s.length===0||s.includes("delete_page");let l=new Set,u=a.filter(m=>!this.isDataFeedSkill(m)),g=await Promise.all(u.map(async m=>{try{let b=await t.listInstances(m.id);return[m.id,b.instances]}catch{return l.add(m.id),[m.id,[]]}})),p=!1,v=this.canListDrafts?await t.listDrafts().catch(()=>(p=!0,[])):[];if(n!==this.bootstrapGeneration)return;this.instancesBySkill=Object.fromEntries(g),this.loadedSkills=Object.fromEntries(u.map(m=>[m.id,!0])),this.failedSkills=l,this.drafts=v,this.draftsFailed=p,this.canListDrafts&&!p&&this.emitCountsChanged(),this.loaded=!0,e.preserveView||(this.initialPageId?await this.openPage(this.initialPageId):this.initialSkillId?this.openSkill(this.initialSkillId):this.initialDraftId&&await this.openDraft(this.initialDraftId))}catch(s){this.errorMessage=s instanceof Error?s.message:String(s)}}isDataFeedSkill(e){return!Ae(e.id)&&e.role==="helper"&&e.backend?.kind==="sql_view"}get userSkills(){return this.skills.filter(e=>!Ae(e.id)&&!this.isDataFeedSkill(e)).sort((e,t)=>{let n=e.role==="report"?0:1,s=t.role==="report"?0:1;return n-s})}get dataFeedSkills(){return this.skills.filter(e=>this.isDataFeedSkill(e))}get systemSkills(){return this.skills.filter(e=>Ae(e.id))}instanceLabel(e,t){let n=e.frontmatter??{};if(typeof n.title=="string"&&n.title.trim())return n.title.trim();if(typeof n.name=="string"&&n.name.trim())return n.name.trim();let s=B(e.page_id,t);return typeof n.description=="string"&&n.description.trim()?`${s} \xB7 ${n.description.trim()}`:s||(e.page_id.split("/").pop()?.replace(/\.md$/i,"")??e.page_id)}async ensureSkillInstances(e){let t=this.transport;if(!(!t||this.loadedSkills[e]||this.loadingSkills[e])){this.loadingSkills={...this.loadingSkills,[e]:!0};try{let n=await t.listInstances(e);if(this.instancesBySkill={...this.instancesBySkill,[e]:n.instances},this.loadedSkills={...this.loadedSkills,[e]:!0},this.failedSkills.has(e)){let s=new Set(this.failedSkills);s.delete(e),this.failedSkills=s}}catch{let n=new Set(this.failedSkills);n.add(e),this.failedSkills=n}finally{let{[e]:n,...s}=this.loadingSkills;this.loadingSkills=s}}}resolvePageTitle(e,t){if(t&&t.trim()&&t.trim()!==e)return t.trim();for(let s of Object.values(this.instancesBySkill)){let a=s.find(d=>d.page_id===e);if(a){let d=a.frontmatter?.title??a.frontmatter?.name;if(typeof d=="string"&&d.trim())return d.trim()}}return(e.split("/").pop()??e).replace(/\.md$/i,"")}findInstance(e,t){let n=t&&this.instancesBySkill[t]?[this.instancesBySkill[t]]:Object.values(this.instancesBySkill);for(let s of n){let a=s.find(d=>d.page_id===e||t&&B(d.page_id,t)===e);if(a)return a}}edgeTitle(e){return this.resolvePageTitle(this.findInstance(e.page_id,e.skill)?.page_id??e.page_id,e.title)}async openEdge(e){this.contextOpen=!1,e.skill&&!e.page_id.includes("/")?await this.openWikilink(`[[${e.skill}::${e.page_id}]]`):await this.openPage(e.page_id)}isNewPageDraft(e){return!e.base_sha256&&!this.findInstance(e.target_page_id)}async onSearchInput(e){let t=e.target.value;this.searchQuery=t;let n=++this.searchGeneration,s=t.trim();if(!s||!this.transport){this.searchHits=[],this.searching=!1;return}this.searching=!0;try{let a=await this.transport.search(s);n===this.searchGeneration&&(this.searchHits=a.hits)}catch(a){n===this.searchGeneration&&(this.errorMessage=K(a))}finally{n===this.searchGeneration&&(this.searching=!1)}}async openPage(e){let t=this.transport;if(!t)return;let n=this.navigate({kind:"page",pageId:e});this.loadingPage=!0;try{let[s,a]=await Promise.all([t.expand(e,!0,!0,!0),t.neighbours(e,"both").catch(()=>({page_id:e,inbound:[],outbound:[]}))]);if(n!==this.loadGeneration)return;this.neighbours=a,this.showPage(s,e)}catch(s){n===this.loadGeneration&&(this.errorMessage=K(s))}finally{n===this.loadGeneration&&(this.loadingPage=!1)}}openSkill(e){this.navigate({kind:"skill",skillId:e})}async openDraft(e){let t=this.transport;if(!t)return;let n=this.navigate({kind:"draft",draftId:e}),s="";try{let[a,d]=await Promise.all([t.getDraft(e),t.diffDraft?t.diffDraft(e).catch(g=>{s=K(g)}):Promise.resolve(void 0)]);if(n!==this.loadGeneration)return;this.activeDraft=a,this.activeDraftDiff=d,this.diffError=s;let l=this.findInstance(a.target_page_id),u=l?this.resolvePageTitle(l.page_id):void 0;this.draftTab=vr(a,d,u).defaultTab}catch(a){n===this.loadGeneration&&(this.errorMessage=K(a))}}async openWikilink(e){let t=this.transport;if(!t)return;let n=this.loadGeneration;try{let s=await t.resolve(e);if(n!==this.loadGeneration)return;s.exists&&s.page?.page_id?await this.openPage(s.page.page_id):this.errorMessage=`Unresolved wikilink: ${e}`}catch(s){this.errorMessage=s instanceof Error?s.message:String(s)}}async saveRaw(){let e=this.transport,t=this.activePage;if(!e||!t?.page?.page_id)return;let n=this.loadGeneration;this.saving=!0,this.errorMessage="",this.statusMessage="";try{let s=this.skills.find(d=>d.id===t.page?.skill),a=await e.updatePage(t.page.page_id,this.rawContent,t.content_sha256??"",s?.autonomy);if(n!==this.loadGeneration)return;if(a.held_for_review)this.rawBaseline=this.rawContent,this.statusMessage="Change held for review as a pending draft.";else{let d=await e.expand(t.page.page_id,!0,!0,!0);if(n!==this.loadGeneration)return;this.showPage(d,t.page.page_id),this.statusMessage=`Saved${a.new_version?` (${a.new_version})`:""}.`}}catch(s){n===this.loadGeneration&&(this.errorMessage=K(s))}finally{this.saving=!1}}async decideDraft(e,t){if(!this.transport||this.deciding)return;let n=this.loadGeneration,s=Sr(e);this.deciding=!0,this.decidingAction=t,this.confirmDiscard=!1,this.errorMessage="";try{if((t==="approve"?await this.transport.promoteDraft(e.draft_id):await this.transport.discardDraft(e.draft_id))?.ok===!1)throw new Error(`The draft could not be ${t==="approve"?"approved":"discarded"}.`);this.drafts=this.drafts.filter(d=>d.draft_id!==e.draft_id),this.emitCountsChanged(),n===this.loadGeneration&&this.navigate({kind:"home"}),this.statusMessage=`${t==="approve"?"Approved":"Discarded"}: ${s}`,await this.bootstrap({preserveView:!0})}catch(a){this.errorMessage=K(a)}finally{this.deciding=!1,this.decidingAction=void 0}}toggleSkillExpanded(e){let t=!this.expandedSkills[e];this.expandedSkills={...this.expandedSkills,[e]:t},t&&this.ensureSkillInstances(e)}buildOverview(){let e=this.userSkills,t=[{id:"open",title:"Skills",tone:"neutral",headline:`${e.length} skill${e.length===1?"":"s"}`,empty:"No skills loaded yet.",items:e.slice(0,6).map(n=>({key:`skill:${n.id}`,label:n.title??n.id,detail:n.summary??n.description,tone:"neutral"}))}];return this.canListDrafts&&t.push({id:"decisions",title:"Pending Drafts",tone:this.drafts.length||this.draftsFailed?"attention":"ok",headline:this.draftsFailed?"Could not load drafts":this.drafts.length?`${this.drafts.length} waiting for review`:"All caught up",empty:this.draftsFailed?"Refresh to try again.":"No drafts waiting for review.",items:this.drafts.map(n=>({key:`draft:${n.draft_id}`,label:Sr(n),detail:`${this.isNewPageDraft(n)?"New page":"Update"} \xB7 ${n.reason??n.target_page_id}`,tone:"attention"}))}),{updatedAt:new Date().toISOString(),focusOn:!1,tiles:t}}buildContextDetails(){let e=this.activePage;if(!e?.page)return;let t=Object.entries(e.frontmatter??{}).filter(([n,s])=>!Pt.has(n)&&zt(s).trim()!=="").slice(0,8).map(([n,s])=>({k:n,v:zt(s)}));return{rootEventId:"explorer",nodeId:e.page.page_id,detail:{kindLabel:e.page.page_kind,title:typeof e.frontmatter.title=="string"?e.frontmatter.title:e.page.slug??e.page.page_id,rows:[...t,...e.page.last_written_by?[{k:"Last written by",v:e.page.last_written_by}]:[]],sideTitle:"",side:[]}}}openTrigger(e,t="",n="run"){this.triggerSkill=e,this.triggerPageId=t,this.triggerMode=n,this.triggerOpen=!0}get pageCapabilities(){return["show-raw","open-wikilink","open-page","view-skill","start-skill","refresh",...this.hostCapabilities]}askHost(e,t){re(this.hostCapabilities,e)&&this.dispatchEvent(new CustomEvent(`escurel-${e}`,{detail:t,bubbles:!0,composed:!0}))}onDetailsMessage(e){let t=e.detail;t.type==="details-action"&&t.message.type==="open-wikilink"&&this.openWikilink(t.message.wikilink)}onPageMessage(e){let t=e.detail;if(t.type==="show-runs"){let n=this.activePage?.page?.page_id;n&&this.askHost("show-runs",{pageId:n})}else if(t.type==="open-run")this.askHost("open-run",{runId:t.runId});else if(t.type==="open-thread")this.askHost("open-thread",{rootEventId:t.rootEventId});else if(t.type==="refresh")this.activeView.kind==="page"&&this.openPage(this.activeView.pageId);else if(t.type==="show-raw")this.rawMode=!0;else if(t.type==="open-wikilink")this.openWikilink(t.wikilink);else if(t.type==="open-page"||t.pageId){let n=t.pageId;n&&this.openPage(n)}else if(t.type==="view-skill"){let n=t.skill||this.activePage?.page?.skill;n&&this.openSkill(n)}else if(t.type==="start-skill"){let n=t.mode==="plan"?"plan":"run",s=this.activePage?.page?.page_id??"";this.openTrigger(t.skill,s,n)}}onOverviewMessage(e){let t=e.detail;t.type==="refresh"?this.bootstrap():t.type==="open"&&t.key&&(t.key.startsWith("skill:")?this.openSkill(t.key.slice(6)):t.key.startsWith("draft:")?this.openDraft(t.key.slice(6)):t.key.startsWith("page:")&&this.openPage(t.key.slice(5)))}renderSkillItem(e){let t=this.instancesBySkill[e.id]??[],n=!!this.expandedSkills[e.id],s=this.activeView.kind==="skill"&&this.activeView.skillId===e.id,a=!!this.loadedSkills[e.id],d=!!this.loadingSkills[e.id],l=this.failedSkills.has(e.id)?"\u2014":d?"\u2026":a?String(t.length):"feed",u=e.title??e.id;return o`
      <li class="skill-group">
        <button
          class=${`skill-row ${s?"active":""}`}
          title=${u}
          @click=${()=>{this.toggleSkillExpanded(e.id),this.openSkill(e.id)}}
        >
          <span class="skill-label">
            <span class="skill-chevron" aria-hidden="true">${n?"\u25BE":"\u25B8"}</span>
            <span class="row-ellipsis">${u}</span>
          </span>
          <span class="count-badge">${l}</span>
        </button>
        ${n?o`
              <ul class="list instance-list">
                ${d&&!t.length?o`<li class="muted loading-row">Loading…</li>`:t.map(g=>{let p=this.activeView.kind==="page"&&this.activeView.pageId===g.page_id,v=this.instanceLabel(g,e.id);return o`
                        <li>
                          <button
                            class=${`instance-row ${p?"active":""}`}
                            title=${v}
                            @click=${()=>void this.openPage(g.page_id)}
                          >
                            <span class="row-ellipsis">${v}</span>
                          </button>
                        </li>
                      `})}
              </ul>
            `:c}
      </li>
    `}renderDraftFieldValue(e,t){let n=Mi(e,t);if(!n)return o`—`;let s=/\[\[([^\]]+)\]\]/g;if(!s.test(n))return o`${n}`;s.lastIndex=0;let a=[],d=0,l;for(;(l=s.exec(n))!==null;){l.index>d&&a.push(n.slice(d,l.index));let u=(l[1]??"").trim(),[g,p]=u.includes("::")?u.split("::",2):["",u],m=(g?this.instancesBySkill[g]??[]:[]).find(D=>D.page_id===p||D.page_id.endsWith(`/${p}.md`)||D.frontmatter?.id===p),x=(typeof m?.frontmatter?.title=="string"?m.frontmatter.title.trim():typeof m?.frontmatter?.name=="string"?m.frontmatter.name.trim():"")||(m?B(m.page_id):p??u);a.push(o`<button
          type="button"
          class="wikilink-chip"
          title=${u}
          @click=${()=>void(m?this.openPage(m.page_id):this.openWikilink(u))}
        >
          ${x}
        </button>`),d=l.index+l[0].length}return d<n.length&&a.push(n.slice(d)),o`${a}`}renderDraftsSection(e=!1){return this.canListDrafts?o`
      <section class=${`drafts-section${e?" is-urgent":""}`}>
        <div class="section-heading">
          <span>Pending Drafts</span>
          <span class="count-badge">${this.draftsFailed?"\u2014":this.drafts.length}</span>
        </div>
        ${this.drafts.length?o`
              <ul class="list">
                ${this.drafts.map(t=>{let n=this.activeView.kind==="draft"&&this.activeView.draftId===t.draft_id,s=t.author==="anonymous"?"Local agent":t.author,a=Sr(t),d=Me(t.created_at),l=X(t.created_at);return o`
                    <li>
                      <button
                        class=${`draft-item ${n?"active":""}`}
                        title=${`${a}
${t.target_page_id}`}
                        @click=${()=>void this.openDraft(t.draft_id)}
                      >
                        <span class="draft-item-meta">
                          <span class="tag">${this.isNewPageDraft(t)?"New":"Update"}</span>
                          <span class="item-sub" title=${l}
                            >${[s,d].filter(Boolean).join(" \xB7 ")}</span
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
    `:c}renderCatalogue(){let e=this.userSkills,t=this.dataFeedSkills,n=this.systemSkills,s=this.activeView.kind==="skill"&&t.some(l=>l.id===this.activeView.skillId),a=this.activeView.kind==="skill"&&Ae(this.activeView.skillId),d=this.canListDrafts&&this.drafts.length>0;return o`
      <aside class="pane-catalogue" aria-label="Knowledge catalogue">
        <div class="brand-row">
          <button
            class="home-btn"
            @click=${()=>{this.navigate({kind:"home"})}}
          >
            Escurel Explorer
          </button>
          <span class="chip">${e.length}</span>
        </div>

        <input
          class="search-input"
          type="search"
          placeholder="Search knowledge…"
          aria-label="Search knowledge"
          .value=${this.searchQuery}
          @input=${this.onSearchInput}
        />

        ${this.searchQuery.trim()?o`
              <section>
                <div class="section-heading">
                  <span>Search results</span>
                  <span>${this.searching?"\u2026":this.searchHits.length}</span>
                </div>
                ${this.searchHits.length?this.searchHits.map(l=>o`
                        <button
                          class="search-hit"
                          @click=${()=>void this.openPage(l.page_id)}
                        >
                          <span class="hit-title">${l.slug??l.page_id}</span>
                          <span class="hit-snippet">${l.snippet}</span>
                        </button>
                      `):o`<p class="muted">No matching pages.</p>`}
              </section>
            `:c}

        ${d?this.renderDraftsSection(!0):c}

        <section>
          <div class="section-heading"><span>Skills</span></div>
          <ul class="list">
            ${e.map(l=>this.renderSkillItem(l))}
          </ul>
          ${t.length?o`
                <details class="system-skills data-feeds" ?open=${s}>
                  <summary>Data feeds (${t.length})</summary>
                  <ul class="list">
                    ${t.map(l=>this.renderSkillItem(l))}
                  </ul>
                </details>
              `:c}
          ${n.length?o`
                <details class="system-skills" ?open=${a}>
                  <summary>System skills (${n.length})</summary>
                  <ul class="list">
                    ${n.map(l=>this.renderSkillItem(l))}
                  </ul>
                </details>
              `:c}
        </section>

        ${d?c:this.renderDraftsSection(!1)}
      </aside>
    `}renderDocument(){let e=this.activeView,t=o`
      ${this.errorMessage?o`<div class="banner error" role="alert">${this.errorMessage}</div>`:c}
      ${this.statusMessage?o`<div class="banner" role="status">${this.statusMessage}</div>`:c}
    `;if(e.kind==="home")return o`
        <main class="pane-document">
          ${this.deciding?o`<div
                class="escurel-progress-bar"
                role="progressbar"
                aria-label=${this.decidingAction==="discard"?"Discarding draft\u2026":"Approving draft\u2026"}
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
      `;if(e.kind==="skill"){let d=this.skills.find(u=>u.id===e.skillId),l=d?qi(d,this.instancesBySkill[d.id]??[],[]):void 0;return o`
        <main class="pane-document">
          <div class="doc-toolbar">
            <span class="muted doc-path">skill/${e.skillId}</span>
            <div class="toolbar-actions">
              <button
                type="button"
                class="context-toggle"
                data-action="toggle-context"
                aria-expanded=${this.contextOpen?"true":"false"}
                @click=${()=>{this.contextOpen=!this.contextOpen}}
              >
                Info
              </button>
              <button
                type="button"
                class="primary"
                data-action="run-with-harness"
                @click=${()=>this.openTrigger(e.skillId,"","run")}
              >
                Run with Harness…
              </button>
              ${this.isPageDeletable(e)?o`<button
                    type="button"
                    class="btn-delete"
                    data-action="delete-page"
                    ?disabled=${this.deleting}
                    @click=${()=>{let u=`markdown/skills/${e.skillId}.md`;this.confirmDeletePageId=this.confirmDeletePageId===u?void 0:u}}
                  >
                    Delete
                  </button>`:c}
            </div>
          </div>
          ${this.confirmDeletePageId===`markdown/skills/${e.skillId}.md`?o`<div class="confirm-wrap">
                ${ae({message:`Delete skill "${d?.title||e.skillId}"?`,button:"Delete skill",detail:"Only skills with no remaining records can be deleted."},()=>void this.executeDeletePage(`markdown/skills/${e.skillId}.md`,d?.title||e.skillId,"skill"),()=>{this.confirmDeletePageId=void 0},{busy:this.deleting,busyLabel:"Deleting\u2026"})}
              </div>`:c}
          <div class="doc-measure">
            ${t}
            <escurel-skill-page
              .model=${l}
              .hostCapabilities=${["open-page","start-skill"]}
              @escurel-message=${u=>{u.detail.type==="open-page"&&u.detail.pageId?this.openPage(u.detail.pageId):u.detail.type==="start-skill"&&u.detail.skill&&this.openTrigger(u.detail.skill,"",u.detail.mode==="plan"?"plan":"run")}}
            ></escurel-skill-page>
          </div>
        </main>
      `}if(e.kind==="draft"){let d=this.activeDraft,l=d?this.findInstance(d.target_page_id):void 0,u=l?this.resolvePageTitle(l.page_id):void 0,g=d?vr(d,this.activeDraftDiff,u):void 0,p=!!g?.renderedBody,v=!!(g?.truncated&&!(g.isNewPage&&p)),m=this.draftTab==="changes"&&g&&(g.isNewPage||g.blockChanges.length===0)&&p?"preview":this.draftTab,b=d?.author==="anonymous"?"Local agent":d?.author??"";return o`
        <main class="pane-document">
          ${this.deciding?o`<div
                class="escurel-progress-bar"
                role="progressbar"
                aria-label=${this.decidingAction==="discard"?"Discarding draft\u2026":"Approving draft\u2026"}
              ></div>`:c}
          <div class="doc-measure">
          ${t}
          ${d&&g?o`
                <section class=${`draft-hero is-${g.verdict}`} aria-label="Approval decision">
                  <div class="draft-hero-top">
                    <div class="draft-hero-main">
                      <div class="draft-verdict-row">
                        <span class=${`draft-verdict-pill is-${g.verdict}`}>
                          ${g.verdictLabel}
                        </span>
                        <span class="muted">
                          Proposed by ${b}${d.created_at?` \xB7 ${X(d.created_at)}`:""}
                        </span>
                      </div>
                      <h1 class="draft-hero-title">${g.headline}</h1>
                      <p class="draft-impact">${g.effectSummary}</p>
                    </div>
                    <div class="toolbar-actions">
                      <button
                        type="button"
                        class="context-toggle"
                        data-action="toggle-context"
                        aria-expanded=${this.contextOpen?"true":"false"}
                        @click=${()=>{this.contextOpen=!this.contextOpen}}
                      >
                        Info
                      </button>
                      <button
                        class="primary draft-approve"
                        ?disabled=${this.deciding}
                        @click=${()=>void this.decideDraft(d,"approve")}
                      >
                        ${this.deciding&&this.decidingAction==="approve"?o`<span class="escurel-spinner" aria-hidden="true"></span>Approving…`:g.approveLabel}
                      </button>
                      <button
                        class="draft-discard"
                        ?disabled=${this.deciding}
                        @click=${()=>{this.confirmDiscard=!0}}
                      >
                        Discard
                      </button>
                    </div>
                  </div>
                  ${g.reason?o`<div class="draft-reason-callout">
                        <span class="draft-reason-label">Why</span>
                        <span>${g.reason}</span>
                      </div>`:c}
                  ${this.confirmDiscard?ae({message:"Discard this draft?",detail:"The proposed change is dropped. The current page stays as it is.",button:"Discard draft"},()=>void this.decideDraft(d,"discard"),()=>{this.confirmDiscard=!1},{busy:this.deciding&&this.decidingAction==="discard",busyLabel:"Discarding\u2026"}):c}
                </section>
                ${this.diffError?o`<div class="banner error" role="alert">
                      Could not load the list of changes: ${this.diffError} Read the full Markdown
                      below before you decide.
                    </div>`:c}
                ${v?o`<div class="banner" role="note">
                      Preview shortened. The full proposed text is below.
                    </div>`:c}
                <div class="draft-structured-diff">
                  ${g.baseMoved?o`<div class="diff-badge warn">Target changed since draft — promotion may need a merge.</div>`:c}
                  ${g.keyFields.length?o`
                        <div class="section-heading">
                          <span>${g.isNewPage?"Key fields":"Changed fields"}</span>
                        </div>
                        <div class="draft-fields-grid">
                          ${g.keyFields.map(x=>o`
                              <div class=${`draft-field-card ${x.kind}`}>
                                <span class="draft-field-label" title=${x.key}>${x.label}</span>
                                <span class="draft-field-value">
                                  ${x.kind==="changed"?o`<span class="draft-field-from">${this.renderDraftFieldValue(x.key,x.fromText)}</span><span class="draft-field-to">→ ${this.renderDraftFieldValue(x.key,x.toText)}</span>`:x.kind==="removed"?o`<span class="draft-field-from">${this.renderDraftFieldValue(x.key,x.fromText)}</span>`:x.kind==="added"?o`<span class="draft-field-to">+ ${this.renderDraftFieldValue(x.key,x.toText)}</span>`:o`${this.renderDraftFieldValue(x.key,x.toText)}`}
                                </span>
                              </div>
                            `)}
                        </div>
                      `:c}
                  ${!g.isNewPage&&g.blockChanges.length||p?o`
                        ${!g.isNewPage&&g.blockChanges.length&&p?o`<div class="draft-tabs" role="tablist" aria-label="Draft content view">
                              <button
                                type="button"
                                role="tab"
                                aria-selected=${m==="changes"?"true":"false"}
                                class=${`draft-tab-btn${m==="changes"?" active":""}`}
                                @click=${()=>{this.draftTab="changes"}}
                              >
                                Changes (${g.blockChanges.length})
                              </button>
                              <button
                                type="button"
                                role="tab"
                                aria-selected=${m==="preview"?"true":"false"}
                                class=${`draft-tab-btn${m==="preview"?" active":""}`}
                                @click=${()=>{this.draftTab="preview"}}
                              >
                                Rendered preview
                              </button>
                            </div>`:c}
                        ${m==="changes"&&!g.isNewPage&&g.blockChanges.length?o`
                              ${g.blockChanges.map(x=>o`
                                  <div class="diff-block-card">
                                    <div class="diff-block-head">
                                      <span class=${`diff-kind-pill ${x.kind}`}>${x.kindLabel}</span>
                                      <span>${x.anchor}</span>
                                    </div>
                                    <div class="diff-block-body">${x.preview}</div>
                                  </div>
                                `)}
                            `:p?o`<div
                                class="draft-preview-card md"
                                @escurel-wikilink=${x=>void this.openWikilink(x.detail)}
                              >
                                ${Q(g.renderedBody)}
                              </div>`:c}
                      `:c}
                </div>
                <div class="draft-diff">
                  <details
                    class="raw-draft-details"
                    ?open=${!this.activeDraftDiff||!g.keyFields.length&&!g.blockChanges.length&&!p||v}
                  >
                    <summary>Raw proposed Markdown &amp; technical details</summary>
                    <escurel-review-preview
                      .view=${{sections:[{id:"draft-summary",title:"Technical summary",blocks:[{type:"facts",rows:[{label:"Target",value:d.target_page_id},{label:"Draft ID",value:d.draft_id},{label:"Author",value:b},{label:"Status",value:d.status},...d.base_sha256?[{label:"Base SHA",value:d.base_sha256.slice(0,16)}]:[],...g.boilerplateFields.length?[{label:"Metadata",value:g.boilerplateFields.map(x=>`${x.key}: ${x.toText??x.fromText??""}`).join(" \xB7 ")}]:[]]}]}],actions:[],forms:[]}}
                    ></escurel-review-preview>
                    <pre>${d.content}</pre>
                  </details>
                </div>
              `:this.errorMessage?c:o`<p class="muted loading-note">Loading draft…</p>`}
          </div>
        </main>
      `}let n=(this.neighbours?.inbound?.length??0)+(this.neighbours?.outbound?.length??0),s=this.loadingPage||this.saving||this.deleting,a=this.saving?"Saving changes\u2026":this.deleting?"Deleting record\u2026":"Loading page\u2026";return o`
      <main class="pane-document">
        ${s?o`<div class="escurel-progress-bar" role="progressbar" aria-label=${a}></div>`:c}
        <div class="doc-toolbar">
          <span class="muted doc-path" title=${e.pageId}>${Ce(e.pageId)}</span>
          <div class="toolbar-actions">
            <button
              type="button"
              class="context-toggle"
              data-action="toggle-context"
              aria-expanded=${this.contextOpen?"true":"false"}
              @click=${()=>{this.contextOpen=!this.contextOpen}}
            >
              ${n>0?`Info (${n})`:"Info"}
            </button>
            <button
              type="button"
              class="primary"
              data-action="run-with-harness"
              @click=${()=>this.openTrigger(this.activePage?.page?.skill??e.pageId.split("/")[1]??"",e.pageId,"run")}
            >
              Run with Harness…
            </button>
            ${this.activePage?o`<button
                  class="toggle-raw"
                  @click=${()=>{this.rawMode=!this.rawMode}}
                >
                  ${this.rawMode?"Page view":"Raw Markdown"}
                </button>`:c}
            ${this.rawMode&&this.activePage?o`
                  <button
                    class="primary save-raw"
                    data-action="save-raw"
                    ?disabled=${this.saving}
                    @click=${()=>void this.saveRaw()}
                  >
                    ${this.saving?o`<span class="escurel-spinner" aria-hidden="true"></span>Saving…`:"Save"}
                  </button>
                `:c}
            ${this.isPageDeletable(e)?o`<button
                  type="button"
                  class="btn-delete"
                  data-action="delete-page"
                  ?disabled=${this.deleting}
                  @click=${()=>{this.confirmDeletePageId=this.confirmDeletePageId===e.pageId?void 0:e.pageId}}
                >
                  Delete
                </button>`:c}
          </div>
        </div>
        ${this.confirmDeletePageId===e.pageId?o`<div class="confirm-wrap">
              ${ae({message:`Delete "${this.resolvePageTitle(e.pageId,this.activePageModel?.title)}"?`,button:"Delete",detail:"Removes this record from Explore and search (archived in history)."},()=>void this.executeDeletePage(e.pageId,this.resolvePageTitle(e.pageId,this.activePageModel?.title),"page",this.activePage?.page?.skill),()=>{this.confirmDeletePageId=void 0},{busy:this.deleting,busyLabel:"Deleting\u2026"})}
            </div>`:c}
        ${t}
        ${this.rawMode?o`
              <div class="raw-wrap">
                <textarea
                  class="raw-editor"
                  aria-label="Raw Markdown editor"
                  .value=${this.rawContent}
                  @input=${d=>{this.rawContent=d.target.value}}
                ></textarea>
              </div>
            `:this.loadingPage&&!this.activePage?o`<p class="muted loading-note"><span class="escurel-spinner" aria-hidden="true"></span>Loading page…</p>`:this.errorMessage&&!this.activePageModel?c:o`
              <div class="doc-measure">
                <escurel-page-as-ui
                  .model=${this.activePageModel}
                  .hostCapabilities=${this.pageCapabilities}
                  .hideViewToggle=${!0}
                  @escurel-message=${this.onPageMessage}
                ></escurel-page-as-ui>
              </div>
            `}
      </main>
    `}isPageDeletable(e){if(!this.canDeletePage||!this.transport?.deletePage)return!1;if(e.kind==="skill"){let t=this.skills.find(n=>n.id===e.skillId);return!!(t&&t.layer==="overlay"&&!Ae(t.id))}if(e.kind==="page"&&this.activePage){let t=this.activePage.page?.skill??"";if(Ae(t))return!1;let n=this.skills.find(d=>d.id===t);if(String(this.activePage.frontmatter?.layer??n?.layer??"overlay").startsWith("base@"))return!1;let a=n?.backend?.kind;return!(a==="sql_view"||a==="openapi"||a==="mcp")}return!1}async executeDeletePage(e,t,n,s){if(!(!this.transport?.deletePage||this.deleting)){this.deleting=!0,this.errorMessage="",this.statusMessage="";try{let a=await this.transport.deletePage(e);if(a?.ok===!1){let d=a.issues?.map(l=>l.message).filter(Boolean).join("; ")||`Could not delete ${t}.`;this.errorMessage=d,this.confirmDeletePageId=void 0;return}this.confirmDeletePageId=void 0,n==="page"&&s?this.openSkill(s):this.navigate({kind:"home"}),this.statusMessage=`Deleted: ${t}`,await this.bootstrap({preserveView:!0})}catch(a){this.errorMessage=K(a),this.confirmDeletePageId=void 0}finally{this.deleting=!1}}}renderContextRail(){let e=this.activeView.kind==="page"?void 0:this.buildContextDetails(),t=this.neighbours?.inbound??[],n=this.neighbours?.outbound??[],s=this.activePage,a=this.activeView,d=a.kind==="skill"?this.skills.find(l=>l.id===a.skillId):void 0;return o`
      <aside class="pane-context" aria-label="Context rail">
        <div class="context-drawer-head">
          <strong>Info</strong>
          <button
            type="button"
            data-action="close-context"
            @click=${()=>{this.contextOpen=!1}}
          >
            Close
          </button>
        </div>
        ${a.kind==="page"&&s?.page?o`
              <div class="context-card">
                <h3>Provenance</h3>
                <dl class="meta-dl">
                  <dt>Skill</dt>
                  <dd>${s.page.skill}</dd>
                  <dt>Review</dt>
                  <dd>${this.skills.find(l=>l.id===s.page?.skill)?.autonomy??"review"}</dd>
                  ${s.page.last_written_by?o`<dt>Updated by</dt>
                        <dd>${s.page.last_written_by}</dd>`:c}
                </dl>
                ${s.content_sha256?o`<details class="tech-meta">
                      <summary>Technical details</summary>
                      <dl class="meta-dl">
                        <dt>Page ID</dt>
                        <dd>${s.page.page_id}</dd>
                        <dt>SHA-256</dt>
                        <dd>${s.content_sha256.slice(0,16)}</dd>
                      </dl>
                    </details>`:c}
              </div>
            `:e?o`<escurel-details
              .shown=${e}
              .hostCapabilities=${["details-action"]}
              @escurel-message=${this.onDetailsMessage}
            ></escurel-details>`:o`
              <div class="context-card">
                <h3>
                  ${a.kind==="draft"?"Draft info":a.kind==="skill"?"Skill info":"Knowledge Base"}
                </h3>
                <dl class="meta-dl">
                  ${a.kind==="draft"&&this.activeDraft?o`
                        <dt>Target</dt>
                        <dd>${B(this.activeDraft.target_page_id)}</dd>
                        <dt>Status</dt>
                        <dd>${this.activeDraft.status}</dd>
                        <dt>Author</dt>
                        <dd>${this.activeDraft.author==="anonymous"?"Local agent":this.activeDraft.author}</dd>
                      `:d?o`
                          <dt>Skill</dt>
                          <dd>${d.id}</dd>
                          <dt>Records</dt>
                          <dd>${(this.instancesBySkill[d.id]??[]).length}</dd>
                          <dt>Review</dt>
                          <dd>${d.autonomy??"review"}</dd>
                        `:o`
                          <dt>Skills</dt>
                          <dd>${this.userSkills.length}</dd>
                          ${this.canListDrafts?o`<dt>Pending drafts</dt>
                                <dd>${this.drafts.length}</dd>`:c}
                        `}
                </dl>
              </div>
            `}

        <div class="context-card">
          <h3>Backlinks (${t.length})</h3>
          ${t.length?o`
                <ul class="list">
                  ${t.map(l=>o`
                      <li>
                        <button
                          class="edge-link"
                          title=${l.page_id}
                          @click=${()=>void this.openEdge(l)}
                        >
                          <span class="item-stack">
                            <span class="item-title">← ${this.edgeTitle(l)}</span>
                            <span class="item-sub">${B(l.page_id)}</span>
                          </span>
                        </button>
                      </li>
                    `)}
                </ul>
              `:o`<p class="muted">No inbound backlinks.</p>`}
        </div>

        <div class="context-card">
          <h3>Outbound links (${n.length})</h3>
          ${n.length?o`
                <ul class="list">
                  ${n.map(l=>o`
                      <li>
                        <button
                          class="edge-link"
                          title=${l.page_id}
                          @click=${()=>void this.openEdge(l)}
                        >
                          <span class="item-stack">
                            <span class="item-title">→ ${this.edgeTitle(l)}</span>
                            <span class="item-sub">${B(l.page_id)}</span>
                          </span>
                        </button>
                      </li>
                    `)}
                </ul>
              `:o`<p class="muted">No outbound links.</p>`}
        </div>
      </aside>
    `}render(){return o`
      <div class=${`shell${this.contextOpen?" context-open":""}`}>
        ${this.renderCatalogue()} ${this.renderDocument()} ${this.renderContextRail()}
      </div>
      <escurel-trigger-dialog
        .open=${this.triggerOpen}
        .transport=${this.transport}
        .skill=${this.triggerSkill}
        .pageId=${this.triggerPageId}
        .mode=${this.triggerMode}
        .skills=${this.skills}
        .runtimes=${this.runtimes}
        @escurel-close=${()=>{this.triggerOpen=!1}}
        @escurel-triggered=${e=>{this.statusMessage=`Queued manual run event ${e.detail.eventId}.`}}
      ></escurel-trigger-dialog>
    `}};h([y({attribute:!1})],S.prototype,"hostCapabilities",2),h([y({attribute:!1})],S.prototype,"transport",2),h([y({type:String})],S.prototype,"initialPageId",2),h([y({type:String})],S.prototype,"initialSkillId",2),h([y({type:String})],S.prototype,"initialDraftId",2),h([f()],S.prototype,"skills",2),h([f()],S.prototype,"instancesBySkill",2),h([f()],S.prototype,"expandedSkills",2),h([f()],S.prototype,"loadedSkills",2),h([f()],S.prototype,"loadingSkills",2),h([f()],S.prototype,"drafts",2),h([f()],S.prototype,"canListDrafts",2),h([f()],S.prototype,"canDeletePage",2),h([f()],S.prototype,"confirmDeletePageId",2),h([f()],S.prototype,"deleting",2),h([f()],S.prototype,"searchQuery",2),h([f()],S.prototype,"searchHits",2),h([f()],S.prototype,"searching",2),h([f()],S.prototype,"activeView",2),h([f()],S.prototype,"activePage",2),h([f()],S.prototype,"activePageModel",2),h([f()],S.prototype,"activeDraft",2),h([f()],S.prototype,"activeDraftDiff",2),h([f()],S.prototype,"neighbours",2),h([f()],S.prototype,"contextOpen",2),h([f()],S.prototype,"rawMode",2),h([f()],S.prototype,"rawContent",2),h([f()],S.prototype,"saving",2),h([f()],S.prototype,"loadingPage",2),h([f()],S.prototype,"statusMessage",2),h([f()],S.prototype,"errorMessage",2),h([f()],S.prototype,"loaded",2),h([f()],S.prototype,"runtimes",2),h([f()],S.prototype,"triggerOpen",2),h([f()],S.prototype,"triggerSkill",2),h([f()],S.prototype,"triggerPageId",2),h([f()],S.prototype,"triggerMode",2),h([f()],S.prototype,"deciding",2),h([f()],S.prototype,"decidingAction",2),h([f()],S.prototype,"confirmDiscard",2),h([f()],S.prototype,"diffError",2),h([f()],S.prototype,"draftTab",2),h([f()],S.prototype,"failedSkills",2),h([f()],S.prototype,"draftsFailed",2);function Sr(i){let r=/^---\r?\n([\s\S]*?)\r?\n---/.exec(i.content??"")?.[1];return(/^(?:title|name):[ \t]*(.+)$/m.exec(r??"")?.[1]??/^#[ \t]+(.+)$/m.exec(i.content??"")?.[1])?.trim().replace(/^(["'])(.*)\1$/,"$2")||B(i.target_page_id)}function Jo(i){return{id:i||"page",description:"",required_frontmatter:[],optional_frontmatter:[],is_event_typed:!1,visibility:"public",owner_field:null,backend:{kind:"git"},capabilities:{writable:!0,granularity:"page",search:"hybrid",supports_crdt:!1},layer:"overlay",autonomy:"review"}}customElements.get("escurel-knowledge-explorer")||customElements.define("escurel-knowledge-explorer",S);var fn=[{kind:"tool_call",glyph:"\u2192",word:"Tool call",plural:"Tool calls"},{kind:"tool_result",glyph:"\u2190",word:"Result",plural:"Results"},{kind:"message",glyph:"\xB6",word:"Message",plural:"Messages"},{kind:"error",glyph:"!",word:"Error",plural:"Errors"},{kind:"command",glyph:"$",word:"Command",plural:"Commands"}],gn=new Map(fn.map(i=>[i.kind,i])),je=class extends R{constructor(){super(...arguments);this.hiddenKinds=new Set}static{this.styles=[F,I`
      :host {
        display: block;
      }
      .toolbar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
        margin: 0 0 8px;
      }
      .kinds {
        display: flex;
        flex-wrap: wrap;
        gap: 4px;
      }
      button {
        font: inherit;
        color: var(--vscode-button-secondaryForeground);
        background: var(--vscode-button-secondaryBackground);
        border: 1px solid var(--vscode-button-border, var(--vscode-contrastBorder, transparent));
        padding: 2px 8px;
        cursor: pointer;
      }
      button:hover:not([aria-disabled='true']) {
        background: var(--vscode-button-secondaryHoverBackground);
      }
      button:focus-visible,
      .records:focus-visible {
        outline: 2px solid var(--vscode-focusBorder);
        outline-offset: 2px;
      }
      button[aria-pressed='false'] {
        background: transparent;
        color: var(--escurel-muted);
        text-decoration: line-through;
      }
      button[aria-disabled='true'] {
        opacity: 0.55;
        cursor: not-allowed;
      }
      .stepper {
        display: flex;
        align-items: center;
        gap: 6px;
        margin-left: auto;
      }
      .step-status {
        color: var(--escurel-muted);
      }
      .records {
        list-style: none;
        margin: 0;
        padding: 0;
      }
      .record {
        display: grid;
        grid-template-columns: 6.5em 7em 1fr auto;
        gap: 2px 10px;
        align-items: baseline;
        padding: 5px 4px;
        border-bottom: 1px solid var(--escurel-border);
      }
      .record[aria-current='step'] {
        background: var(--vscode-list-inactiveSelectionBackground);
        outline: 1px solid var(--vscode-focusBorder);
      }
      .kind {
        font-weight: 600;
        white-space: nowrap;
      }
      .glyph {
        display: inline-block;
        width: 1.1em;
        margin-right: 4px;
        text-align: center;
      }
      .record.error .kind,
      .record.error .summary {
        color: var(--vscode-errorForeground);
      }
      .name {
        font-family: var(--vscode-editor-font-family, monospace);
        overflow-wrap: anywhere;
      }
      .summary {
        grid-column: 3;
        overflow-wrap: anywhere;
      }
      .when {
        grid-column: 4;
        grid-row: 1;
        white-space: nowrap;
        color: var(--escurel-muted);
        font-size: 0.9em;
      }
      .offset {
        grid-column: 1;
        grid-row: 1;
        color: var(--escurel-muted);
        font-variant-numeric: tabular-nums;
      }
      .record .kind {
        grid-column: 2;
        grid-row: 1;
      }
      .record .name {
        grid-column: 3;
        grid-row: 1;
      }
      .record .summary {
        grid-row: 2;
      }
      .note,
      .transcript-empty {
        color: var(--escurel-muted);
      }
      .transcript-empty.failed {
        color: var(--vscode-errorForeground);
      }
    `]}willUpdate(e){e.has("state")&&this.state?.status!=="ready"&&(this.cursor=void 0)}shown(e){return e.filter(t=>!this.hiddenKinds.has(t.kind))}toggle(e){let t=new Set(this.hiddenKinds);t.has(e)?t.delete(e):t.add(e),this.hiddenKinds=t,this.cursor=void 0}step(e,t){t!==0&&(this.cursor=Math.min(Math.max(0,e),t-1))}async begin(e){this.step(0,e),await this.updateComplete,this.renderRoot.querySelector(".step-next")?.focus()}onKey(e,t){if(this.cursor===void 0)return;let s={ArrowRight:this.cursor+1,ArrowDown:this.cursor+1,ArrowLeft:this.cursor-1,ArrowUp:this.cursor-1,Home:0,End:t-1}[e.key];s!==void 0&&(e.preventDefault(),this.step(s,t))}render(){let e=this.state;if(!e||e.status==="loading")return o`<p class="note" role="status">Loading the transcript…</p>`;if(e.status!=="ready")return o`<p
        class="transcript-empty ${e.status==="error"?"failed":""}"
        role=${e.status==="error"?"alert":"status"}
      >
        ${e.message}
      </p>`;if(e.records.length===0)return o`<p class="transcript-empty" role="status">The transcript is empty.</p>`;let t=this.shown(e.records),n=this.cursor!==void 0,s=n?t.slice(0,this.cursor+1):t,a=n?t[this.cursor]:void 0,d=new Set(e.records.map(l=>l.attempt)).size;return o`
      <div class="toolbar">
        <div class="kinds" role="group" aria-label="Show kinds">
          ${fn.map(({kind:l,plural:u})=>{let g=e.records.filter(p=>p.kind===l).length;return g?o`<button
                  class="kind-filter"
                  aria-pressed=${this.hiddenKinds.has(l)?"false":"true"}
                  @click=${()=>this.toggle(l)}
                >
                  ${u} (${g})
                </button>`:c})}
        </div>
        <div class="stepper" role="group" aria-label="Replay">
          ${n?o`
                  <button
                    aria-disabled=${this.cursor===0?"true":c}
                    @click=${()=>this.step(this.cursor-1,t.length)}
                  >
                    Previous
                  </button>
                  <button
                    class="step-next"
                    aria-disabled=${this.cursor===t.length-1?"true":c}
                    @click=${()=>this.step(this.cursor+1,t.length)}
                  >
                    Next
                  </button>
                  <button @click=${()=>this.cursor=void 0}>Show all</button>
                  <span class="step-status" role="status" aria-live="polite"
                    >Step ${this.cursor+1} of ${t.length}:
                    ${gn.get(a.kind).word}</span
                  >
                `:o`<button
                  aria-disabled=${t.length===0?"true":c}
                  @click=${()=>void this.begin(t.length)}
                >
                  Step through
                </button>`}
        </div>
      </div>
      ${t.length===0?o`<p class="transcript-empty">Every kind is hidden. Turn one back on above.</p>`:o`<ol
              class="records"
              aria-label="Transcript"
              tabindex=${n?"0":c}
              @keydown=${l=>this.onKey(l,t.length)}
            >
              ${s.map(l=>{let u=gn.get(l.kind);return o`<li
                  class="record ${l.kind==="error"?"error":""}"
                  data-kind=${l.kind}
                  aria-current=${a&&a.i===l.i?"step":c}
                >
                  <span class="offset"
                    >${l.offsetMs!==void 0?`+${wr(l.offsetMs,{tenths:!0})}`:""}</span
                  >
                  <span class="kind"
                    ><span class="glyph" aria-hidden="true">${u.glyph}</span>${u.word}</span
                  >
                  ${l.name?o`<span class="name" title=${l.digest??""}>${l.name}</span>`:c}
                  ${d>1||l.attempt>1?o`<span class="when">attempt ${l.attempt}</span>`:c}
                  <span class="summary">${l.summary}</span>
                </li>`})}
            </ol>`}
    `}};h([y({attribute:!1})],je.prototype,"state",2),h([f()],je.prototype,"hiddenKinds",2),h([f()],je.prototype,"cursor",2);customElements.define("escurel-run-transcript",je);function mn(i){if(i<1024)return`${i} B`;let r=e=>String(Math.round(e*10)/10);return i<1024*1024?`${r(i/1024)} KB`:`${r(i/(1024*1024))} MB`}function vn(i){if(i<1)return"< 1 ms";if(i<1e3)return`${Math.round(i)} ms`;let r=i/1e3;if(r<60)return`${Math.round(r*10)/10} s`;let e=Math.round(r);return`${Math.floor(e/60)} min ${e%60} s`}var Zo={list_inbox:"Read the inbox",list_events:"Read events",list_instances:"Looked up records",list_skills:"Read the skills",query_instance:"Queried records",expand:"Opened a page",read_page:"Read a page",search:"Searched",resolve:"Followed a link",neighbours:"Looked at related pages",create_draft:"Proposed a change",update_page:"Changed a page",capture_event:"Filed an event",assign_event:"Handed an event on",apply_op:"Edited a page",close_session:"Saved its edits",report_progress:"Reported progress"};function ea(i){let r=Zo[i];if(r)return r;let e=i.replace(/[_-]+/g," ").trim();return e?e.charAt(0).toUpperCase()+e.slice(1):"Tool call"}var ta="The gateway records the size and timing of each call, not its arguments or its result.",ra="Open a step to see what it asked and what came back. Both are shortened, and credentials are removed.";function yn(i){return i.some(r=>r.argsSummary||r.resultSummary)?ra:ta}function ct(i){if(!i)return"";try{return JSON.stringify(JSON.parse(i),null,2)}catch{return i}}function bn(i){if(i<=0)return"0";if(i<1e3)return`${Math.round(i)} ms`;if(i<6e4)return`${Math.round(i/100)/10} s`;let r=Math.round(i/1e3),e=Math.floor(r/60),t=r%60;return t===0?`${e} min`:`${e} min ${t} s`}var ia=1e4,na=1,sa=90,xn=[1,2,5,10,20,50,100,200,500,1e3,2e3,5e3,1e4,15e3,3e4,6e4,12e4,3e5,6e5,18e5,36e5],oa=1e4,aa=5;function Rr(i){let r=i.map(e=>Y(e.at)?.getTime());if(!(i.length===0||r.some(e=>e===void 0)))return r}function Ir(i){return i.length>1&&i.every(r=>r===i[0])}function kn(i,r,e){let t=Math.min(...i),n=Y(e)?.getTime();if(n===void 0||n>=t)return t;let s=Math.max(...r.map((d,l)=>i[l]+d.durationMs));return t-n>Math.max(oa,(s-t)*aa)?t:n}function wn(i,r){let e=Rr(i);if(!e||Ir(e))return;let t=kn(e,i,r),n=Math.max(...i.map((s,a)=>e[a]+s.durationMs));return{zero:t,totalMs:Math.max(n-t,1)}}function $n(i){let r=Rr(i);return r&&Ir(r)?`All ${i.length} steps ran within the same second.`:void 0}function _n(i,r){let e=wn(i,r);if(!e)return;let t=xn.find(s=>e.totalMs/s<=5)??xn.at(-1),n=[];for(let s=0;s<=e.totalMs;s+=t){let a=s/e.totalMs*100;a<=sa&&n.push({percent:a,label:bn(s)})}return{totalMs:e.totalMs,ticks:n,endLabel:bn(e.totalMs)}}function Tn(i,r){let e=Rr(i),t=Y(r)?.getTime(),n=t!==void 0&&e&&!Ir(e)?kn(e,i,r):t,s=i.reduce((l,u)=>Math.max(l,u.durationMs),0),a=wn(i,r),d=l=>a&&a.totalMs<ia&&l>=1&&l%1e3!==0?`${Math.round(l)} ms`:vn(l);return i.map((l,u)=>{let g=Y(l.at)?.getTime(),p=l.status==="error"||l.status==="rejected",v=s>0?Math.round(l.durationMs/s*100):0,m=0,b=v;return a&&g!==void 0&&(b=Math.min(100,Math.max(l.durationMs/a.totalMs*100,na)),m=Math.min((g-a.zero)/a.totalMs*100,100-b)),{seq:l.seq,ordinal:u+1,tool:l.tool,label:ea(l.tool),outcome:l.status==="error"?"failed":l.status,failed:p,detail:l.errorCode??"",offset:n!==void 0&&g!==void 0?`+${d(Math.max(0,g-n))}`.replace("+< 1 ms","+0 ms"):"",duration:vn(l.durationMs),barPercent:v,leftPercent:m,widthPercent:b,sizes:`sent ${mn(l.bytes.request)} \xB7 received ${mn(l.bytes.response)}`,args:ct(l.argsSummary),result:ct(l.resultSummary)}})}var Sn={ATTRIBUTE:1,CHILD:2,PROPERTY:3,BOOLEAN_ATTRIBUTE:4,EVENT:5,ELEMENT:6},Rn=i=>(...r)=>({_$litDirective$:i,values:r}),Ut=class{constructor(r){}get _$AU(){return this._$AM._$AU}_$AT(r,e,t){this._$Ct=r,this._$AM=e,this._$Ci=t}_$AS(r,e){return this.update(r,e)}update(r,e){return this.render(...e)}};var Er=class extends Ut{constructor(e){super(e);this.prev=new Map;if(e.type!==Sn.ELEMENT)throw new Error("cspStyle() can only be used in element position (<div ${cspStyle(...)}>).")}render(e){return ne}update(e,[t]){let s=e.element.style,a=new Map;for(let[d,l]of Object.entries(t))l==null||l===""||a.set(d,String(l));for(let d of this.prev.keys())a.has(d)||s.removeProperty(d);for(let[d,l]of a)this.prev.get(d)!==l&&s.setProperty(d,l);return this.prev=a,ne}},te=Rn(Er);var da=i=>i.slice(-6);function In(i){let r=i.targetPageId?B(i.targetPageId):"";return{title:i.skill&&r?`${i.skill} on ${r}`:i.skill||`Run ${da(i.runId)}`,id:i.runId}}var la=new Set(["processed","failed","dead_letter","cancelled"]);function En(i,r){return i==="in_progress"&&la.has(r)?"unfinished":i}var jt=i=>Math.round(i).toLocaleString("en-US");function Cn(i){let r=(e,t)=>`${e.toFixed(1).replace(/\.0$/,"")}${t}`;return i<1e3?String(Math.round(i)):i<1e6?r(i/1e3,"k"):r(i/1e6,"M")}function ca(i){return i===0?"$0":i>=1?`$${i.toFixed(2)}`:`$${Number(i.toPrecision(2))}`}var pa="cost unavailable";function An(i){let r=i.costUsd!==void 0?ca(i.costUsd):pa,e=i.model?`model ${i.model}`:void 0,t=`${jt(i.inputTokens)} input tokens`,n=`${jt(i.outputTokens)} output tokens`;return{text:[`${Cn(i.inputTokens)} in`,`${Cn(i.outputTokens)} out`,r].filter(Boolean).join(" \xB7 "),label:`Cost: ${[t,n,r,e].filter(Boolean).join(", ")}`,title:[`Input ${jt(i.inputTokens)} tokens`,`output ${jt(i.outputTokens)} tokens`,r,e].filter(Boolean).join(" \xB7 ")}}var ua={completed:"\u2713",in_progress:"\u25D0",pending:"\u25CB",blocked:"!",unfinished:"\u25CC"},ha=i=>{switch(cn(i)){case"check":return we();case"sync":return qe();case"cross":return Ht();default:return He()}};function ga(i){return i.disposition==="unconfirmed"?"Unconfirmed tool outcome":i.currentUnavailable?"Recorded outcome; current page or draft unavailable":i.branch?"Current base page unavailable":"Recorded outcome; the page was not named"}var ee=class extends R{constructor(){super(...arguments);this.tab="details";this.steerText="";this.steerPending=!1;this.transcriptAsked=!1;this.loadingMore=!1;this.controlPending=!1}static{this.styles=[F,ke,oe,I`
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
    `]}willUpdate(e){e.has("view")&&(this.loadingMore=!1,this.confirming=void 0,this.releaseControls(),this.transcriptAsked&&this.transcript?.status==="pending"&&this.view&&this.view.status!=="running"&&this.send({type:"load-transcript"})),e.has("steerReply")&&this.steerReply&&(this.steerPending=!1,this.steerReply.sent&&(this.steerText=""))}openTab(e,t=!1){this.tab=e,e==="transcript"&&!this.transcriptAsked&&(this.transcriptAsked=!0,this.transcript={status:"loading"},this.send({type:"load-transcript"})),t&&this.updateComplete.then(()=>this.renderRoot.querySelector(`#tab-${e}`)?.focus())}onTabKey(e){let t=e.key==="ArrowRight"||e.key==="ArrowLeft"?this.tab==="details"?"transcript":"details":e.key==="Home"?"details":e.key==="End"?"transcript":void 0;t&&(e.preventDefault(),this.openTab(t,!0))}sendSteer(){if(this.steerPending)return;let e=st(this.steerText);this.steerProblem=e,!e&&(this.steerPending=!0,this.steerReply=void 0,this.send({type:"steer",text:this.steerText}))}heldBySection(e){let t=e.heldBy;if(!t)return c;let n=kr(t.until);return o`<div data-testid="run-held-by">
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
        @input=${s=>{this.steerText=s.target.value,this.steerProblem&&(this.steerProblem=st(this.steerText))}}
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
          >${n.toLocaleString("en-US")} / ${ur.toLocaleString("en-US")}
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
              #${t.n}${t.requestedBy?o` · from ${t.requestedBy}`:c}${t.at?o` · ${X(t.at)}`:c}
            </div>
            <pre class="injection-text">${t.text}</pre>
          </div>`)}
    </section>`:c}disconnectedCallback(){clearTimeout(this.pendingTimer),super.disconnectedCallback()}releaseControls(){clearTimeout(this.pendingTimer),this.controlPending=!1}axis(e){let t=_n(e.calls,e.startedAt);if(!t){let n=$n(e.calls);return n?o`<p class="trace-same-time">${n}</p>`:c}return o`<div class="trace-axis" aria-hidden="true">
      ${t.ticks.map((n,s)=>o`<span class="tick ${s===0?"first":""}" ${te({left:`${n.percent}%`})}
            >${n.label}</span
          >`)}
      <span class="axis-end">${t.endLabel}</span>
    </div>`}onControl(e,t){if(!(!t.enabled||this.controlPending)){if($e(t.action)&&this.confirming!==t.action){this.confirming=t.action;return}this.confirming=void 0,this.controlPending=!0,clearTimeout(this.pendingTimer),this.pendingTimer=setTimeout(()=>this.releaseControls(),5e3),t.action==="fix-skill"&&e.skill?this.send({type:"view-skill",skill:e.skill}):this.send({type:"run-control",action:t.action,runId:e.runId})}}loadMore(e){this.loadingMore||(this.loadingMore=!0,this.requestUpdate(),this.send({type:"load-more-calls",after:e}))}send(e){this.dispatchEvent(new CustomEvent("escurel-message",{detail:e,bubbles:!0,composed:!0}))}controlHint(e){let t=(e.controls??[]).find(n=>!n.enabled&&n.disabledReason)?.disabledReason;return t?o`<p class="control-hint" id="control-hint">${t}</p>`:c}render(){if(this.error)return o`
        <div class="status-message error" role="alert">
          ${this.error.message}
          ${this.error.canReconnect?o`<button class="reconnect" @click=${()=>this.send({type:"refresh"})}>
                  Reconnect
                </button>`:o`<span>Close this panel and open the run again.</span>`}
        </div>
      `;let e=this.view;return e?o`
      <header>
        <h1>${In(e).title}</h1>
        <span class="chip status-chip ${e.tone}"
          >${ha(e.status)}${de(e.status)}</span
        >
        ${e.usage?(()=>{let t=An(e.usage);return o`<span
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
        ${this.confirming&&$e(this.confirming)?ae($e(this.confirming),()=>{let t=(e.controls??[]).find(n=>n.action===this.confirming);t&&this.onControl(e,t)},()=>this.confirming=void 0):c}
      </header>
      ${e.failure?o`<div class="failure-banner" role="alert">
              <strong>${e.status==="dead_letter"?"Gave up:":"Failed:"}</strong>
              ${e.failure}
            </div>`:c}
      <div class="meta">
        <span>${an(e)}</span>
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
                ${B(e.targetPageId)}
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
              <escurel-run-transcript .state=${this.transcript}></escurel-run-transcript>
            </div>`:this.detailsPanel(e)}
    `:o`<div class="status-message" role="status">Loading run…</div>`}outputsSection(e){let t=new Set,n=[...e.calls].reverse().filter(u=>{let g=u.output;return g?!g.draftId||g.disposition==="unconfirmed"?!0:t.has(g.draftId)?!1:(t.add(g.draftId),!0):!1}).reverse(),s=n.filter(u=>u.output?.disposition==="committed").length,a=n.filter(u=>u.output?.disposition==="proposed"&&!u.output.currentUnavailable).length,d=n.filter(u=>u.output?.disposition==="discarded").length,l=n.filter(u=>u.output?.disposition==="unconfirmed").length;return o`<section class="outputs" aria-label="Outputs">
      <h2>Outputs</h2>
      <p>
        ${n.length?o`Recorded: ${s} committed ${s===1?"change":"changes"};
              ${a} ${a===1?"draft":"drafts"} awaiting review; ${d}
              discarded; ${l} unconfirmed`:"No recorded outputs \u2014 outcome unknown"}
      </p>
      ${n.map(u=>o`<div>
            ${u.output.disposition} ·
            ${u.output.draftId||(u.output.branch?u.output.basePageId:u.output.pageId)?o`<button
                    class="link output-link"
                    @click=${()=>this.send({type:"open-output",seq:u.seq})}
                  >
                    ${u.output.draftId?"Review":u.output.branch?"Open current base page":"Open current page"}
                    ${B((u.output.branch?u.output.basePageId:u.output.pageId)??u.output.draftId)}
                  </button>`:ga(u.output)}
            ${u.output.branch?o`<span>Overlay: ${u.output.pageId} (${u.output.branch})</span>`:c}
            ${u.output.version?o`<span> @ ${u.output.version}</span>`:c}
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
              <div class="md summary-card">${Q(e.summary)}</div>
            </section>`:c}
      <section aria-label="Plan">
        <h2>Plan</h2>
        ${e.plan.length?o`<div class="plan-list">
                ${e.plan.map(t=>{let n=En(t.status,e.status);return o`
                    <div class="plan-step ${n}">
                      <span class="glyph" aria-hidden="true">${ua[n]}</span
                      ><span class="step-text">${t.step}</span
                      ><span class="step-status"
                        >${n==="unfinished"?"not finished":n.replace("_"," ")}</span
                      >
                    </div>
                  `})}
              </div>`:o`<p class="muted">${ln(e.status)}</p>`}
        ${e.planNote?o`<div class="md plan-note">${Q(e.planNote)}</div>`:c}
      </section>
      <section aria-label="What the agent did">
        <h2>What the agent did</h2>
        ${e.calls.length?o`<p class="timeline-note">
                Each bar shows when a step ran and how long it took. ${yn(e.calls)}
              </p>`:c}
        ${this.axis(e)}
        ${e.calls.length?Tn(e.calls,e.startedAt).map(t=>o`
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
                        ><span ${te({left:`${t.leftPercent}%`,width:`${t.widthPercent}%`})}></span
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
                        >${X(t.startedAt)||"\u2014"} →
                        ${X(t.endedAt)||"\u2014"}</span
                      ><span>· ${Ot(t.startedAt,t.endedAt)||"\u2014"}</span
                      ><span>· ${t.outcome}</span>
                    </div>
                    ${t.error?o`<div class="attempt-error">${t.error}</div>`:c}
                  </div>
                `):o`<p class="muted">${dn(e.status)}</p>`}
      </section>
    </div>`}};h([y({attribute:!1})],ee.prototype,"view",2),h([y({attribute:!1})],ee.prototype,"error",2),h([y({attribute:!1})],ee.prototype,"transcript",2),h([y({attribute:!1})],ee.prototype,"steerReply",2),h([f()],ee.prototype,"tab",2),h([f()],ee.prototype,"steerText",2),h([f()],ee.prototype,"steerProblem",2),h([f()],ee.prototype,"steerPending",2),h([f()],ee.prototype,"controlPending",2),h([f()],ee.prototype,"confirming",2);customElements.define("escurel-run-detail",ee);var fa={event:W`<path d="M9 1.5 3.5 9H8l-1 5.5L12.5 7H8z" />`,cascade:W`<path d="M3 2.5v4.5a2.5 2.5 0 0 0 2.5 2.5H12" /><path d="m9.5 7 2.5 2.5-2.5 2.5" />`,run:W`<circle cx="8" cy="8" r="6" /><path d="M6.8 5.6v4.8L10.6 8z" />`,changeset:W`<circle cx="4.5" cy="3.5" r="1.5" /><circle cx="4.5" cy="12.5" r="1.5" /><circle cx="11.5" cy="12.5" r="1.5" /><path d="M4.5 5v6M11.5 11V6.5A2 2 0 0 0 9.5 4.5H7.5" />`,page:W`<path d="M4 1.5h5l3 3v10H4z" /><path d="M9 1.5v3h3M6 8h4M6 10.5h4" />`};function Pn(i){return W`<svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">${fa[i]}</svg>`}function Mn(){return W`<svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false"><circle cx="8" cy="5" r="2.6" /><path d="M2.8 14c.6-3 2.7-4.4 5.2-4.4s4.6 1.4 5.2 4.4" /></svg>`}var Hu=.4,qu=2.5;function Fn(i){return Math.min(2.5,Math.max(.4,i))}function Cr(i,r,e){let t=Fn(e);if(i.zoom===0)return{x:i.x,y:i.y,zoom:t};let n=t/i.zoom;return{x:r.x-(r.x-i.x)*n,y:r.y-(r.y-i.y)*n,zoom:t}}function Ln(i,r,e=0,t=2.5){if(i.width<=0||i.height<=0||r.width<=0||r.height<=0)return{x:0,y:0,zoom:1};let n=Math.max(1,r.width-e*2),s=Math.max(1,r.height-e*2),a=n/i.width,d=s/i.height,l=Math.min(t,Fn(Math.min(a,d))),u=i.width*l,g=i.height*l;return{x:(r.width-u)/2,y:(r.height-g)/2,zoom:l}}function Bn(i,r,e,t=0){let n=r.x*i.zoom+i.x,s=(r.x+r.width)*i.zoom+i.x,a=r.y*i.zoom+i.y,d=(r.y+r.height)*i.zoom+i.y,l=t,u=e.width-t,g=t,p=e.height-t,v=i.x,m=i.y;return n<l?v=i.x+(l-n):s>u&&(v=i.x-(s-u)),a<g?m=i.y+(g-a):d>p&&(m=i.y-(d-p)),{x:v,y:m,zoom:i.zoom}}function Dn(i,r){let e;i.kind==="run"?e="run":i.kind==="changeset"?e="changeset":i.kind==="draft"?e="page":e=i.id===r?"event":"cascade";let t=e==="page"?i.skill:e==="run"&&i.pageId?`on ${B(i.pageId,i.skill)}`:void 0;return{type:e,label:e,icon:e,accent:e,...t?{qualifier:t}:{}}}function zn(i){switch(i){case"processed":return{text:"done",icon:"check"};case"promoted":return{text:"applied",icon:"check"};case"inbox":return{text:"waiting",icon:"clock"};case"open":return{text:"open",icon:"clock"};case"planned":return{text:"plan ready",icon:"clock"};case"running":return{text:"running",icon:"sync"};case"failed":return{text:"failed",icon:"cross"};case"dead_letter":return{text:"gave up",icon:"cross"};case"cancelled":return{text:"cancelled",icon:"cross"};case"discarded":return{text:"discarded",icon:"cross"};default:return{text:i.replaceAll("_"," "),icon:"none"}}}function On(i){switch(i){case"processed":case"promoted":return"ok";case"failed":case"dead_letter":case"cancelled":case"discarded":return"bad";case"inbox":case"open":case"planned":case"running":return"wait";default:return"neutral"}}var Nn=i=>i<.85;function ma(i){let r=i.lanes.map(t=>t.y).sort((t,n)=>t-n),e=t=>{let n=0;return r.forEach((s,a)=>{t.y+t.height/2>=s&&(n=a)}),n};return i.nodes.filter(t=>!t.hidden).map(t=>({n:t,lane:e(t)})).sort((t,n)=>t.lane-n.lane||t.n.x-n.n.x||t.n.y-n.n.y).map(t=>t.n)}function Hn(i,r){let e=ma(r);if(e.length===0)return;let t=new Map(i.nodes.map(a=>[a.id,a])),n=e.find(a=>t.get(a.id)?.needsYou);return n?n.id:(e.find(a=>a.id===i.rootEventId)??e[0])?.id}var Pr=(i,r,e)=>Math.min(e,Math.max(r,i)),Ar=24;function qn(i,r,e){let{width:t,height:n}=i.bounds,s=t>e.width,a=e.height>0&&n>e.height,d=r?i.nodes.find(p=>p.id===r):void 0;if(!d||!s&&!a)return{x:0,y:0,zoom:1};let l=0;if(s){let p=i.nodes.filter(x=>!x.hidden&&x.x<d.x).reduce((x,D)=>x===void 0||D.x>x?D.x:x,void 0),v=d.x-Ar,m=p!==void 0?p-Ar:void 0,b=m!==void 0&&d.x+d.width+Ar-m<=e.width;l=Pr(-(b?m:v),e.width-t,0)}let u=d.y+d.height/2,g=a?Pr(e.height/2-u,e.height-n,0):0;return{x:l,y:g,zoom:1}}function Vn(i,r,e){let t=(n,s,a)=>{let d=n*i.zoom;if(s<=0||d<=s)return;let l=s/d;return{size:l,pos:Pr(-a/d,0,1-l)}};return{h:t(r.width,e.width,i.x),v:t(r.height,e.height,i.y)}}function Wn(i,r,e){if(e<=0)return 0;let t=new Set(i.nodes.filter(s=>!s.hidden).map(s=>s.x)),n=0;for(let s of t)s*r.zoom+r.x>=e&&(n+=1);return n}var xa=40,J=class extends R{constructor(){super(...arguments);this.clock=()=>new Date;this.focusedNodeId="";this.selectedNodeId="";this.hoveredNodeId="";this.viewport={x:0,y:0,zoom:1};this.isPanning=!1;this.firstViewApplied=!1;this.areaSize={width:0,height:0};this.panStart={x:0,y:0};this.viewportStart={x:0,y:0}}static{this.styles=[F,I`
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
    `]}willUpdate(e){if(e.has("view")&&this.view?.rootEventId!==this.lastRootEventId&&(this.lastRootEventId=this.view?.rootEventId,this.firstViewApplied=!1),this.selectedNodeId&&(e.has("view")||e.has("layout"))&&!this.view?.nodes.some(t=>t.id===this.selectedNodeId)&&(this.selectedNodeId=""),e.has("focus")||e.has("layout")){let t=this.layout?.nodes.filter(s=>!s.hidden)??[];t.some(s=>s.id===this.focusedNodeId)||(this.focusedNodeId=this.focus?.first&&t.some(s=>s.id===this.focus?.first)?this.focus.first:t[0]?.id??"")}}updated(){let e=this.shadowRoot?.querySelector(".canvas-area")??void 0;if(this.observeArea(e),this.firstViewApplied||!this.layout||!this.view||!e||!e.clientWidth)return;this.firstViewApplied=!0;let t=qn(this.layout,Hn(this.view,this.layout),{width:e.clientWidth,height:e.clientHeight});queueMicrotask(()=>{this.viewport=t})}observeArea(e){if(e===this.observedArea||(this.resizeObserver?.disconnect(),this.observedArea=e,!e))return;let t=()=>{let n=this.observedArea;n&&(n.clientWidth!==this.areaSize.width||n.clientHeight!==this.areaSize.height)&&(this.areaSize={width:n.clientWidth,height:n.clientHeight})};queueMicrotask(t),typeof ResizeObserver<"u"&&(this.resizeObserver=new ResizeObserver(t),this.resizeObserver.observe(e))}disconnectedCallback(){this.resizeObserver?.disconnect(),this.resizeObserver=void 0,this.observedArea=void 0,super.disconnectedCallback()}selectNode(e){this.selectedNodeId=e,this.focusedNodeId=e,this.panToFocusedNode()}focusNode(e){this.focusedNodeId=e,this.panToFocusedNode(),this.updateComplete.then(()=>{this.shadowRoot?.querySelector(`.card[data-node-id="${e}"]`)?.focus()})}panToFocusedNode(){let e=this.layout?.nodes.find(n=>n.id===this.focusedNodeId),t=this.shadowRoot?.querySelector(".canvas-area");if(e&&t){let n={width:t.clientWidth||800,height:t.clientHeight||600};this.viewport=Bn(this.viewport,e,n,20)}}renderChip(e){let t=zn(e.text),n=t.icon==="check"?we():t.icon==="cross"?Ht():t.icon==="sync"?qe():t.icon==="clock"?qt():c;return o`<span class="chip ${e.tone} state-${On(e.text)}" title=${e.text}
      >${n}${t.text}</span
    >`}fit(){if(!this.layout)return;let e=this.shadowRoot?.querySelector(".canvas-area"),t={width:e?.clientWidth||800,height:e?.clientHeight||600},n=Ln(this.layout.bounds,t,20,1);this.viewport={...n,y:Math.min(n.y,xa)}}zoomBy(e){let t=this.shadowRoot?.querySelector(".canvas-area"),n={x:(t?.clientWidth||800)/2,y:(t?.clientHeight||600)/2};this.viewport=Cr(this.viewport,n,this.viewport.zoom*e)}send(e){this.dispatchEvent(new CustomEvent("escurel-message",{detail:e,bubbles:!0,composed:!0}))}handlePointerDown(e){let t=e.target;t.closest(".card")||t.closest(".toolbar")||t.closest("button")||(this.isPanning=!0,this.panStart={x:e.clientX,y:e.clientY},this.viewportStart={x:this.viewport.x,y:this.viewport.y},e.currentTarget.setPointerCapture(e.pointerId))}handlePointerMove(e){if(!this.isPanning)return;let t=e.clientX-this.panStart.x,n=e.clientY-this.panStart.y;this.viewport={...this.viewport,x:this.viewportStart.x+t,y:this.viewportStart.y+n}}handlePointerUp(e){if(this.isPanning){this.isPanning=!1;try{e.currentTarget.releasePointerCapture(e.pointerId)}catch{}}}handleWheel(e){e.preventDefault();let t=e.currentTarget.getBoundingClientRect(),n={x:e.clientX-t.left,y:e.clientY-t.top},s=e.deltaY<0?1.1:.9;this.viewport=Cr(this.viewport,n,this.viewport.zoom*s)}handleCardKeydown(e,t){if(e.target===e.currentTarget)switch(e.key){case"ArrowRight":{let n=this.focus?.steps[t]?.next;n&&(e.preventDefault(),this.focusNode(n));break}case"ArrowLeft":{let n=this.focus?.steps[t]?.back;n&&(e.preventDefault(),this.focusNode(n));break}case"ArrowUp":{let n=this.focus?.steps[t]?.up;n&&(e.preventDefault(),this.focusNode(n));break}case"ArrowDown":{let n=this.focus?.steps[t]?.down;n&&(e.preventDefault(),this.focusNode(n));break}case"Enter":{e.preventDefault(),this.send({type:"open-node",nodeId:t});break}case" ":{e.preventDefault(),this.selectNode(t),this.send({type:"select-node",nodeId:t});break}case"Escape":{e.preventDefault(),this.shadowRoot?.querySelector(".toolbar button")?.focus();break}case"+":case"=":{e.preventDefault(),this.zoomBy(1.25);break}case"-":case"_":{e.preventDefault(),this.zoomBy(.8);break}case"0":{e.preventDefault(),this.fit();break}}}treeLevel(e){let t=new Map(this.view?.nodes.map(a=>[a.id,a.parent])),n=1,s=new Set;for(let a=t.get(e);a&&!s.has(a);a=t.get(a))s.add(a),n+=1;return n}renderChangesetDetails(e){let t=e.changeset;if(!t||e.emphasis!=="needs-you")return c;let n=Nt(t.at,this.clock()),s=[t.author,n].filter(Boolean).join(" \xB7 "),a=t.drafts.slice(0,4),d=t.drafts.length-a.length;return o`
      ${s?o`<div class="changeset-author" title="${t.at??""}">${s}</div>`:c}
      <div class="draft-list">
        ${a.map(l=>o`<button
              class="draft-entry"
              title="Open ${l.title}"
              @click=${u=>{u.stopPropagation(),this.send({type:"open-node",nodeId:l.id})}}
            >
              ${l.title}
            </button>`)}
        ${d>0?o`<button
                class="draft-more"
                title="Open the whole changeset"
                @click=${l=>{l.stopPropagation(),this.send({type:"open-node",nodeId:e.id})}}
              >
                +${d} more
              </button>`:c}
      </div>
    `}renderScrollbars(){if(!this.layout)return c;let e=Vn(this.viewport,this.layout.bounds,this.areaSize),t=(s,a)=>{let d=s==="h"?{left:`${a.pos*100}%`,width:`${a.size*100}%`}:{top:`${a.pos*100}%`,height:`${a.size*100}%`};return o`<div
        class="scroll-track ${s}"
        aria-hidden="true"
        @pointerdown=${l=>l.stopPropagation()}
      >
        <div
          class="scroll-thumb ${s}"
          ${te(d)}
          @pointerdown=${l=>this.startThumbDrag(l,s)}
          @pointermove=${l=>this.moveThumbDrag(l)}
          @pointerup=${()=>this.thumbDrag=void 0}
          @pointercancel=${()=>this.thumbDrag=void 0}
        ></div>
      </div>`},n=Wn(this.layout,this.viewport,this.areaSize.width);return o`${e.h?t("h",e.h):c}${e.v?t("v",e.v):c}${n>0?o`<div class="edge-fade" aria-hidden="true"></div>
            <button
              class="edge-more"
              title="Show the rest of the thread"
              @pointerdown=${s=>s.stopPropagation()}
              @click=${()=>this.panRight()}
            >
              ${n} more ${n===1?"stage":"stages"} →
            </button>`:c}`}panRight(){if(!this.layout)return;let e=this.areaSize.width||800,t=e-this.layout.bounds.width*this.viewport.zoom;this.viewport={...this.viewport,x:Math.max(t,this.viewport.x-Math.round(e*.8))}}startThumbDrag(e,t){e.stopPropagation(),this.thumbDrag={axis:t,start:t==="h"?e.clientX:e.clientY,origin:t==="h"?this.viewport.x:this.viewport.y},e.currentTarget.setPointerCapture(e.pointerId)}moveThumbDrag(e){let t=this.thumbDrag;if(!t||!this.layout)return;let n=t.axis==="h"?this.areaSize.width:this.areaSize.height,s=(t.axis==="h"?this.layout.bounds.width:this.layout.bounds.height)*this.viewport.zoom;if(n<=0)return;let a=((t.axis==="h"?e.clientX:e.clientY)-t.start)*(s/n),d=Math.min(0,n-s),l=Math.max(d,Math.min(0,t.origin-a));this.viewport=t.axis==="h"?{...this.viewport,x:l}:{...this.viewport,y:l}}renderCard(e,t,n){let s=e.id===this.focusedNodeId,a=e.id===this.selectedNodeId,d=Dn(e,this.view?.rootEventId??""),l=e.emphasis==="compact",u=e.needsYou,g=[`${d.label}: ${e.title}${d.qualifier?` (${d.qualifier})`:""}`,e.subtitle,e.state,u?`needs you: ${u.text}`:void 0].filter(Boolean).join(", "),p=l||n?[`${d.label}: ${e.title}${d.qualifier?` (${d.qualifier})`:""}`,e.subtitle,e.state,u?.text,...e.meta].filter(Boolean).join(`
`):c,v=e.subtitle&&e.subtitle!==d.label?e.subtitle:void 0,m=e.children.some(b=>this.layout?.nodes.find(D=>D.id===b)?.hidden===!0);return o`
      <div
        class="card type-${d.type} ${l?"compact":""} ${u?"needs-you":""} ${a?"selected":""}"
        data-node-id="${e.id}"
        role="treeitem"
        aria-level="${this.treeLevel(e.id)}"
        aria-selected="${a?"true":"false"}"
        aria-label="${g}"
        title=${p}
        aria-expanded="${e.collapsible?m?"false":"true":c}"
        tabindex="${s?"0":"-1"}"
        ${te({left:`${t.x}px`,top:`${t.y}px`,width:`${t.width}px`,height:`${t.height}px`})}
        @click=${()=>{this.selectNode(e.id),this.send({type:"select-node",nodeId:e.id})}}
        @dblclick=${()=>this.send({type:"open-node",nodeId:e.id})}
        @pointerenter=${()=>this.hoveredNodeId=e.id}
        @pointerleave=${()=>{this.hoveredNodeId===e.id&&(this.hoveredNodeId="")}}
        @keydown=${b=>this.handleCardKeydown(b,e.id)}
      >
        <div class="card-header">
          <span class="type-icon">${Pn(d.type)}</span>
          <span class="card-title" title="${e.title}">${e.title}</span>
          ${e.collapsible?o`<button
                  class="collapse-toggle"
                  aria-label="Toggle collapse ${e.title}"
                  @click=${b=>{b.stopPropagation(),this.send({type:"toggle-collapse",nodeId:e.id})}}
                >
                  ${m?"\u25B6":"\u25BC"}
                </button>`:c}
        </div>
        ${l?o`<div class="compact-line">
                <span class="type-label">${d.label}</span>
                ${d.qualifier?o`<span class="type-qualifier" title=${d.qualifier}
                        >${d.qualifier}</span
                      >`:c}
                ${e.chips.map(b=>this.renderChip(b))}
              </div>`:o`<div class="type-line">
                  <span class="type-label">${d.label}</span>
                  ${d.qualifier?o`<span class="type-qualifier" title=${d.qualifier}
                          >${d.qualifier}</span
                        >`:c}
                  ${v?o`<span class="card-subtitle" title="${v}">${v}</span>`:c}
                </div>
                ${u?o`<div class="needs-row">
                        <span class="needs-badge"
                          >${Mn()}<span class="needs-text">Needs you</span></span
                        >
                        <span class="needs-reason" title="${u.text}">${u.text}</span>
                      </div>`:c}
                ${this.renderChangesetDetails(e)}
                ${e.meta.length&&!e.changeset?.drafts.length?o`<div class="meta-lines">
                        ${e.meta.slice(0,4).map(b=>o`<div class="meta-line">${b}</div>`)}
                      </div>`:c}`}
        ${l?c:o`<div class="card-footer">
                ${e.chips.map(b=>this.renderChip(b))}
                ${u?.reason==="approve-plan"?o`<div class="gate-actions">
                        <button
                          class="approve-btn"
                          @click=${b=>{b.stopPropagation(),this.send({type:"run-control",action:"approve",runId:e.id})}}
                        >
                          Approve plan
                        </button>
                      </div>`:u?.reason==="failed"?o`<div class="gate-actions">
                          <button
                            class="retry-btn"
                            @click=${b=>{b.stopPropagation(),this.send({type:"run-control",action:"retry",runId:e.id})}}
                          >
                            Retry
                          </button>
                        </div>`:c}
                ${e.gate?o`<div class="gate-actions">
                        <button
                          class="promote-btn"
                          aria-disabled=${e.gate.disabledReason?"true":c}
                          @click=${b=>{b.stopPropagation(),!e.gate?.disabledReason&&this.send({type:"promote",changesetId:e.gate?.changesetId,draftId:e.gate?.draftId})}}
                        >
                          ${e.kind==="changeset"?`Promote all ${e.gate.drafts}`:"Promote"}
                        </button>
                        <button
                          class="discard-btn"
                          aria-disabled=${e.gate.disabledReason?"true":c}
                          @click=${b=>{b.stopPropagation(),!e.gate?.disabledReason&&this.send({type:"discard",changesetId:e.gate?.changesetId,draftId:e.gate?.draftId})}}
                        >
                          Discard
                        </button>
                        ${e.kind==="changeset"?o`<button
                                class="review-btn"
                                @click=${b=>{b.stopPropagation(),this.send({type:"open-node",nodeId:e.id})}}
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
      `;if(!this.view||!this.layout||!this.focus)return o`<div class="status-message" role="status">Loading thread…</div>`;if(this.view.nodes.length===0)return o`<div class="status-message empty" role="status">No events in this thread.</div>`;let e=Nn(this.viewport.zoom),t=new Map(this.view.nodes.map(s=>[s.id,s])),n=this.layout.nodes.filter(s=>!s.hidden);return o`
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
          ${te({"--zoom":String(this.viewport.zoom)})}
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
              ${te({transform:`translateX(${this.viewport.x}px)`})}
            >
              ${this.layout.columnHeaders.map(s=>o`<div
                    class="column-header"
                    role="heading"
                    aria-level="2"
                    aria-label=${s.label}
                    ${te({left:`${s.x*this.viewport.zoom}px`})}
                  >
                    ${e?s.label.split("\xB7")[0].trim():s.label}
                  </div>`)}
            </div>
          </div>

          <div
            class="transformed-viewport"
            ${te({transform:`translate(${this.viewport.x}px, ${this.viewport.y}px) scale(${this.viewport.zoom})`})}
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
              ${this.layout.wires.map(s=>{let a=s.from===this.selectedNodeId||s.to===this.selectedNodeId||s.from===this.hoveredNodeId||s.to===this.hoveredNodeId;return W`<path
                  d="${s.path}"
                  class="wire ${s.style} ${a?"emphasised":""}"
                  marker-end="url(#${a?"wire-head-emphasised":"wire-head"})"
                />`})}
            </svg>

            ${this.layout.lanes.filter(s=>s.index>0).map(s=>o`
                  <div
                    class="lane-divider"
                    aria-hidden="true"
                    ${te({top:`${s.y-6}px`,width:`${this.layout.bounds.width}px`})}
                  ></div>
                  <div
                    class="lane-caption"
                    aria-hidden="true"
                    ${te({top:`${s.y-24}px`,left:`${32}px`})}
                  >
                    follow-up${s.title?o` · ${s.title}`:c}
                  </div>
                `)}
            ${n.map(s=>{let a=t.get(s.id);return a?this.renderCard(a,s,e):c})}
          </div>
          ${this.renderScrollbars()}
        </div>
      </div>
    `}};h([y({attribute:!1})],J.prototype,"view",2),h([y({attribute:!1})],J.prototype,"layout",2),h([y({attribute:!1})],J.prototype,"focus",2),h([y({attribute:!1})],J.prototype,"error",2),h([y({attribute:!1})],J.prototype,"clock",2),h([f()],J.prototype,"focusedNodeId",2),h([f()],J.prototype,"selectedNodeId",2),h([f()],J.prototype,"hoveredNodeId",2),h([f()],J.prototype,"viewport",2),h([f()],J.prototype,"isPanning",2),h([f()],J.prototype,"areaSize",2);customElements.get("escurel-thread-canvas")||customElements.define("escurel-thread-canvas",J);var Mr=class extends R{constructor(){super(...arguments);this.onWikilink=e=>{e.stopPropagation(),this.emit({type:"open-wikilink",wikilink:e.detail})}}static{this.properties={state:{attribute:!1}}}static{this.styles=[F,oe,I`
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
          <div class="text md">${Q(e.text)}</div>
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
    `:o`<div class="status" role="status">Loading…</div>`}};customElements.define("escurel-chat",Mr);var Fr=50;function ya(i){let r=/^---\r?\n([\s\S]*?)\r?\n---\r?\n?([\s\S]*)$/.exec(i);if(!r)return{entries:[],body:i};let e=r[1]??"",t=r[2]??"",n=[];for(let s of e.split(/\r?\n/)){let a=s.trim();if(!a||a.startsWith("#"))continue;let d=a.indexOf(":");d<=0||n.push({key:a.slice(0,d).trim(),value:a.slice(d+1).trim().replace(/^["']|["']$/g,"")})}return{entries:n,body:t}}function ka(i){let r=new Set,e=[],t=n=>{for(let s of n)if(s.t==="wikilink")r.add(`[[${s.target}]]`);else if(s.t==="link"){let a=s.c.map(d=>"v"in d?d.v:"").join("");Mt(a,s.href)&&e.push(`Link label "${a}" differs from destination host ${dt(s.href)}`)}else"c"in s&&Array.isArray(s.c)&&t(s.c)};for(let n of Lt(i))if("c"in n&&Array.isArray(n.c))if(n.t==="quote")for(let s of n.c)"c"in s&&Array.isArray(s.c)&&t(s.c);else t(n.c);else if(n.t==="ul"||n.t==="ol")for(let s of n.items)t(s);else n.t==="table"&&(n.head.forEach(t),n.rows.forEach(s=>s.forEach(t)));return{wikilinks:[...r],linkWarnings:e}}function wa(i){return Number.isFinite(i)?new Date(i).toISOString().replace(".000Z","Z"):"unknown"}function $a(){let i=Date.now();return{since:new Date(i-30*864e5).toISOString(),until:new Date(i).toISOString()}}var L=class extends R{constructor(){super(...arguments);this.activeTab="markdown";this.markdownSource="";this.initialQueryRef="";this.loading=!1;this.resolvedLinks={};this.tools=[];this.toolProfile="all";this.agents=[];this.runtimes=[];this.credentials=[];this.endpoints=[];this.endpointProbes=[];this.bindingProbes=[];this.packs=[];this.queryRef="";this.queryParamsText="{}";this.probingEndpoints=!1;this.probingBindings=!1;this.runningQuery=!1;this.webhookConfigured=!1;this.webhookDeliveries=[];this.loadedTabs=new Set}static{this.styles=[F,oe,I`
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
    `]}willUpdate(e){e.has("defaultToolProfile")&&(this.toolProfile=this.defaultToolProfile??"all"),e.has("initialQueryRef")&&this.initialQueryRef&&this.queryRef!==this.initialQueryRef&&(this.queryRef=this.initialQueryRef),e.has("transport")&&this.transport&&(this.toolProfile=this.defaultToolProfile??"all")}updated(e){e.has("transport")&&this.transport?(this.loadedTabs.clear(),queueMicrotask(()=>void this.bootstrap())):e.has("activeTab")&&this.transport&&queueMicrotask(()=>void this.loadTab(this.activeTab))}async bootstrap(){if(this.transport){this.loading=!0,this.error=void 0;try{this.caps=await $i(this.transport),await this.loadTab(this.activeTab)}catch(e){this.error=e instanceof Error?e.message:String(e)}finally{this.loading=!1}}}async loadTab(e,t=!1){if(this.transport&&!(!t&&this.loadedTabs.has(e))){this.error=void 0;try{if(e==="tools")this.tools=this.transport.listToolDescriptors?await this.transport.listToolDescriptors():(await this.transport.listTools()).map(n=>({name:n})),this.loadedTabs.add(e);else if(e==="agents"&&this.caps?.hasAgents){if(this.agents=this.transport.listAgents?await this.transport.listAgents():[],this.caps.isAdmin&&this.transport.usageReport)try{this.agentUsage=await this.transport.usageReport({group_by:["agent"],...$a()}),this.agentUsageNotice=void 0}catch(n){this.agentUsage=void 0,this.agentUsageNotice=n instanceof Error?n.message:"Run metrics require admin access."}else this.agentUsage=void 0,this.agentUsageNotice="30d run and cost metrics require an admin sign-in.";this.loadedTabs.add(e)}else if(e==="runtimes"&&this.caps?.hasRuntimes){let n=this.transport.listRuntimes?await this.transport.listRuntimes():{runtimes:[]};this.runtimes=n.runtimes??[],this.loadedTabs.add(e)}else if(e==="backends"&&this.caps?.hasBackends){let[n,s,a]=await Promise.all([this.transport.listCredentials?.().catch(()=>({credentials:[]})),this.transport.listEndpoints?.().catch(()=>({endpoints:[]})),this.transport.listPacks?.().catch(()=>({packs:[]}))]);this.credentials=n?.credentials??[],this.endpoints=s?.endpoints??[],this.packs=a?.packs??[],this.loadedTabs.add(e)}else if(e==="webhooks"&&this.caps?.hasWebhooks){let n=await this.transport.listWebhookDeliveries?.(100);this.webhookConfigured=!!n?.configured,this.webhookDeliveries=n?.deliveries??[],this.loadedTabs.add(e)}}catch(n){this.error=n instanceof Error?n.message:String(n)}}}selectTab(e){this.activeTab=e}async validateWikilinks(e){if(!this.transport||!e.length)return;let t={...this.resolvedLinks};await Promise.all(e.map(async n=>{try{let s=await this.transport.resolve(n);t[n]=s.exists?"valid":"missing"}catch{t[n]="unchecked"}})),this.resolvedLinks=t}async runEndpointProbe(){if(this.transport?.validateEndpoints){this.probingEndpoints=!0;try{let e=await this.transport.validateEndpoints();this.endpointProbes=e.endpoints??[]}catch(e){this.error=e instanceof Error?e.message:String(e)}finally{this.probingEndpoints=!1}}}async runBindingProbe(){if(this.transport?.validateBindings){this.probingBindings=!0;try{let e=await this.transport.validateBindings();this.bindingProbes=e.bindings??[]}catch(e){this.error=e instanceof Error?e.message:String(e)}finally{this.probingBindings=!1}}}async runQueryInstance(){if(this.transport?.queryInstance){this.runningQuery=!0,this.queryError=void 0;try{let e=this.queryParamsText.trim()?JSON.parse(this.queryParamsText):{};if(!e||typeof e!="object"||Array.isArray(e))throw new Error("Parameters must be a JSON object.");let t={};for(let[n,s]of Object.entries(e))typeof s=="string"||typeof s=="number"||typeof s=="boolean"?t[n]=s:t[n]=JSON.stringify(s);this.queryResult=await this.transport.queryInstance({ref:this.queryRef.trim(),params:t})}catch(e){this.queryError=e instanceof Error?e.message:String(e)}finally{this.runningQuery=!1}}}visibleTabs(){let e=[{id:"markdown",label:"Markdown"},{id:"tools",label:"Tools"}];return this.caps?.hasAgents&&e.push({id:"agents",label:"Agents"}),this.caps?.hasRuntimes&&e.push({id:"runtimes",label:"Runtimes"}),this.caps?.hasBackends&&e.push({id:"backends",label:"Backends & Packs"}),this.caps?.hasWebhooks&&e.push({id:"webhooks",label:"Webhooks & Shadow"}),e}renderMarkdownTab(){let{entries:e,body:t}=ya(this.markdownSource),{wikilinks:n,linkWarnings:s}=ka(t);return o`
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
          <textarea
            class="md-input"
            aria-label="Markdown source"
            placeholder="Paste a page's Markdown here to check its frontmatter and wikilinks."
            .value=${this.markdownSource}
            @input=${a=>{this.markdownSource=a.target.value}}
          ></textarea>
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
                  ${n.map(a=>{let d=this.resolvedLinks[a]??"unchecked";return o`<span class="badge mono ${d==="valid"?"ok":d==="missing"?"bad":""}">${a} · ${d}</span>`})}
                </div>`:o`<div class="muted">No wikilinks found.</div>`}
            ${s.map(a=>o`<div class="error-box">${a}</div>`)}
          </div>
          <div class="card">
            <h3>Preview</h3>
            <div class="preview-box md">${Q(t)}</div>
          </div>
        </div>
      </div>
    `}renderToolsTab(){let e=ut(this.tools,"personal"),t=ut(this.tools,"knowledge"),n=ut(this.tools,this.toolProfile),s=n.filter(u=>(u.scope??"agent")!=="admin"),a=n.filter(u=>u.scope==="admin"),d=(u,g)=>o`
      <div class="card">
        <h2>
          <span>${u}</span>
          <span class="badge">${g.length}</span>
        </h2>
        ${g.length?o`<div class="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th>Tool</th>
                    <th>Safety Badges</th>
                    <th>Description</th>
                  </tr>
                </thead>
                <tbody>
                  ${g.map(p=>o`
                    <tr>
                      <td class="mono">${p.name}</td>
                      <td>
                        <div class="badge-row">
                          <span class="badge ${p.scope==="admin"?"admin":"accent"}"
                            >${p.scope??"agent"}</span
                          >
                          ${p.annotations?.readOnlyHint?o`<span class="badge ok">read-only</span>`:c}
                          ${p.annotations?.destructiveHint?o`<span class="badge bad">destructive</span>`:c}
                          ${p.annotations?.idempotentHint?o`<span class="badge">idempotent</span>`:c}
                          ${p._meta?.ui?.resourceUri?o`<span class="badge accent">mcp-app</span>`:c}
                        </div>
                      </td>
                      <td class="muted">${p.description??""}</td>
                    </tr>
                  `)}
                </tbody>
              </table>
            </div>`:o`<div class="muted">None exposed for this token.</div>`}
      </div>
    `,l=this.toolProfile==="personal"?"Compact surface AI clients receive via ?profile=personal.":this.toolProfile==="knowledge"?"Personal tools plus events, validation, blobs, and SQL queries.":"Every tool exposed by the active server.";return o`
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
        <span class="tool-profile-hint">${l}</span>
      </div>
      ${d("Agent Scope Tools",s)}
      ${a.length?d("Admin Scope Tools",a):c}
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
                  ${this.agents.map(t=>{let n=String(t.frontmatter.id??t.page_id),s=String(t.frontmatter.harness??"default"),a=String(t.frontmatter.model??""),d=Array.isArray(t.frontmatter.skills)?t.frontmatter.skills.map(String).join(", "):"",l=e.get(`agent:${n}`);return o`
                      <tr>
                        <td class="mono">${n}</td>
                        <td>${[s,a].filter(Boolean).join(" \xB7 ")}</td>
                        <td class="mono">${d}</td>
                        <td>${l?`${l.runs} runs`:"\u2014"}</td>
                        <td>${l?`$${l.cost_usd.toFixed(2)}`:"\u2014"}</td>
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
    `}renderBackendsTab(){let e=new Map(this.endpointProbes.map(a=>[a.name,a])),t=this.queryResult?.rows??[],n=t.slice(0,Fr),s=this.queryResult?.schema?.map(a=>a.name)??(n[0]?Object.keys(n[0]):[]);return o`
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
                  ${this.endpoints.map(a=>{let d=e.get(a.name);return o`<tr>
                      <td class="mono">${a.name}</td>
                      <td><span class="badge">${a.kind}</span></td>
                      <td class="mono">${a.base_url}</td>
                      <td>${a.auth_scheme}${a.secret_kind?` (${a.secret_kind})`:""}</td>
                      <td>
                        ${d?o`<span class="badge ${d.status==="ok"?"ok":"bad"}"
                              >${d.status}${d.detail?` \xB7 ${d.detail}`:""}</span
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
        <h3><span>Query Instance Runner</span><span class="badge">max ${Fr} rows</span></h3>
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
                      ${s.map(d=>o`<td class="mono">${String(a[d]??"")}</td>`)}
                    </tr>`)}
                </tbody>
              </table>
              ${t.length>Fr||this.queryResult.truncated?o`<div class="muted">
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
                      <td class="mono muted">${wa(e.at_ms)}</td>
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
    `}};h([y({attribute:!1})],L.prototype,"transport",2),h([y({type:String})],L.prototype,"activeTab",2),h([y({type:String})],L.prototype,"markdownSource",2),h([y({type:String})],L.prototype,"initialQueryRef",2),h([y({type:String})],L.prototype,"defaultToolProfile",2),h([f()],L.prototype,"caps",2),h([f()],L.prototype,"loading",2),h([f()],L.prototype,"error",2),h([f()],L.prototype,"resolvedLinks",2),h([f()],L.prototype,"tools",2),h([f()],L.prototype,"toolProfile",2),h([f()],L.prototype,"agents",2),h([f()],L.prototype,"agentUsage",2),h([f()],L.prototype,"agentUsageNotice",2),h([f()],L.prototype,"runtimes",2),h([f()],L.prototype,"credentials",2),h([f()],L.prototype,"endpoints",2),h([f()],L.prototype,"endpointProbes",2),h([f()],L.prototype,"bindingProbes",2),h([f()],L.prototype,"packs",2),h([f()],L.prototype,"queryRef",2),h([f()],L.prototype,"queryParamsText",2),h([f()],L.prototype,"queryResult",2),h([f()],L.prototype,"queryError",2),h([f()],L.prototype,"probingEndpoints",2),h([f()],L.prototype,"probingBindings",2),h([f()],L.prototype,"runningQuery",2),h([f()],L.prototype,"webhookConfigured",2),h([f()],L.prototype,"webhookDeliveries",2);customElements.get("escurel-inspector-shell")||customElements.define("escurel-inspector-shell",L);function Qt(i){try{let r=JSON.parse(i.body??"{}");return r!==null&&typeof r=="object"&&!Array.isArray(r)?r:{}}catch{return{}}}function H(i){return typeof i=="string"?_(i,400):void 0}function Gt(i){return typeof i=="string"?ge(i,8e3):void 0}function G(i){return typeof i=="number"&&Number.isFinite(i)?i:void 0}function Lr(i){if(!Array.isArray(i))return;let r=new Set(["pending","in_progress","completed","blocked"]),e=i.flatMap(t=>{if(t===null||typeof t!="object")return[];let n=t;return typeof n.step!="string"||!r.has(n.status)?[]:[{step:_(n.step,300),status:n.status}]});return e.length?e:void 0}function _a(i){if(i===null||typeof i!="object")return;let r=i,e=G(r.input_tokens),t=G(r.output_tokens);if(e===void 0&&t===void 0)return;let n=G(r.cost_usd),s=H(r.model);return{inputTokens:e??0,outputTokens:t??0,...n!==void 0?{costUsd:n}:{},...s?{model:s}:{}}}function Ta(i){if(i===null||typeof i!="object")return;let r=i;if(!(typeof r.sha256!="string"||!r.sha256))return{records:G(r.records)??0,bytes:G(r.bytes)??0}}function Br(i,r){let e=i.find(n=>n.label_skill==="escurel:run"&&n.title==="run-finished");return(H(e?Qt(e).status:void 0)??H(r)??"running").trim().toLowerCase()}function Sa(i){for(let r of i){let e=r.provenance?.runner;if(e&&typeof e=="object"){let t=H(e.harness);if(t)return t}}}function Un(i,r){let e,t,n=Number.NEGATIVE_INFINITY,s=-1,a={},d=[],l=new Map;for(let[k,M]of r.entries()){if(M.label_skill!=="escurel:run")continue;let A=Qt(M);if(M.title==="run-inject"){let T=G(A.n);if(T!==void 0&&typeof A.text=="string"&&!l.has(T)){let O=H(A.requested_by),U=Z(M.at);l.set(T,{n:T,text:ge(A.text,8192),...O?{requestedBy:O}:{},...U?{at:U}:{}})}}else if(M.title==="run-attempt"){let T=G(A.attempt);T!==void 0&&d.push({n:T,startedAt:Z(A.started_at),endedAt:Z(A.ended_at),outcome:typeof A.outcome=="string"&&A.outcome.length>0?hi(A.outcome,80):"unknown",error:Gt(A.error)})}else if(M.title==="run-progress"){let T=Lr(A.plan),O=Gt(A.note),U=Y(M.at)?.getTime()??Number.NEGATIVE_INFINITY;(T||O)&&(U>n||U===n&&k>s)&&(T&&(e=T),O!==void 0&&(t=O),n=U,s=k)}else M.title==="run-finished"&&(a=A)}d.sort((k,M)=>k.n-M.n);let u=_a(a.usage),g=Ta(a.transcript),p=Br(r,i?.state),v=["failed","dead_letter"].includes(p)&&[...new Set([H(a.reason),H(a.error),d.at(-1)?.error].map(k=>k?.trim()??"").filter(Boolean))].join(" \u2014 ")||void 0,m=r.filter(k=>k.label_skill==="escurel:run").map(k=>k.provenance?.runner?.skill_revision).find(k=>k&&typeof k=="object"),b=H(m?.page_id),x=H(m?.sha256),D=b&&x&&/^[a-f0-9]{64}$/.test(x)?{pageId:b,sha256:x,...m?.hash_kind==="stored_markdown"||m?.hash_kind==="effective_skill"?{hashKind:m.hash_kind}:{},...H(m?.version)?{version:H(m?.version)}:{}}:void 0;return{...D?{skillRevision:D}:{},runId:i?.id??r.find(k=>k.label_skill==="escurel:run"&&k.run_id!==null)?.run_id??"",status:p,tone:["failed","dead_letter","cancelled"].includes(p)?"failed":["running","processed","planned"].includes(p)?"run":"neutral",harness:H(i?.harness)??H(a.harness)??Sa(r),model:H(i?.model)??H(a.model),autonomy:H(i?.autonomy)??H(a.autonomy),targetPageId:H(i?.target_page_id)??H(a.target_page_id),traceId:H(i?.trace_id)??H(a.trace_id),producedPageId:H(a.produced_instance),startedAt:Z(i?.started_at)??Z(a.started_at),finishedAt:Z(i?.finished_at)??Z(a.finished_at),depth:G(i?.depth)??G(a.depth),attempts:d,maxAttempts:G(i?.max_attempts)??G(a.max_attempts),plan:Lr(a.plan)??e??Lr(i?.plan)??[],...t?{planNote:t}:{},summary:Gt(i?.summary)??Gt(a.summary),...v?{failure:v}:{},toolCallCount:G(i?.tool_calls)??G(a.tool_calls),calls:[],nextAfter:null,...u?{usage:u}:{},...g?{transcript:g}:{},injections:[...l.values()].sort((k,M)=>k.n-M.n)}}var Ra=2200;function Ia(i){let r=n=>typeof n=="string"&&n!==""?ge(n,Ra):void 0,e=r(i.args_summary),t=r(i.result_summary);return{...e!==void 0?{argsSummary:e}:{},...t!==void 0?{resultSummary:t}:{}}}function Ea(i){return{seq:i.seq,tool:_(String(i.tool??""),120),status:_(String(i.status??""),60),errorCode:i.error_code==null?i.error_code:_(String(i.error_code),80),durationMs:G(i.duration_ms)??0,bytes:{request:G(i.request_bytes)??0,response:G(i.response_bytes)??0},at:Z(i.at)??i.at,...Ia(i),...Ca(i)}}function Dr(i,r){let e=i.calls.reduce((s,a)=>Math.max(s,a.seq),0),t=new Map(i.calls.map(s=>[s.seq,s]));for(let s of r.calls)t.set(s.seq,Ea(s));let n=r.calls.reduce((s,a)=>Math.max(s,a.seq),0);return{...i,calls:[...t.values()].sort((s,a)=>s.seq-a.seq),nextAfter:r.calls.length===0&&r.next_after===null?null:n>=e?r.next_after:i.nextAfter}}function Ca(i){let r=i.output;return!r||!["committed","proposed","discarded","unconfirmed"].includes(r.disposition)?{}:{output:{disposition:r.disposition,...typeof r.branch=="string"?{branch:_(r.branch,400)}:{},...typeof r.base_page_id=="string"?{basePageId:_(r.base_page_id,2048)}:{},...r.current_unavailable===!0?{currentUnavailable:!0}:{},...typeof r.page_id=="string"?{pageId:_(r.page_id,2048)}:{},...typeof r.version=="string"?{version:_(r.version,400)}:{},...typeof r.draft_id=="string"?{draftId:_(r.draft_id,400)}:{}}}}var Aa=new Set(["run-started","run-finished","run-planned","run-failed","run-cancelled","run-dead-letter","run-progress","run-heartbeat","run-attempt","run-inject"]);function zr(i){return i.length>6?i.slice(-6):i}function Pa(i){return i.label_skill==="escurel:run"}function Kn(i,r){for(let e of i){if(Pa(e))continue;let t=(e.title??"").trim();if(t&&!Aa.has(t.toLowerCase())&&t!==r)return t}for(let e of i){let t=e.provenance?.runner;if(typeof t?.skill=="string"&&t.skill.trim()&&!t.skill.startsWith("escurel:"))return t.skill.trim();let n=e.provenance?.manual;if(typeof n?.skill=="string"&&n.skill.trim()&&!n.skill.startsWith("escurel:"))return n.skill.trim()}for(let e of i)if(e.label_skill&&!e.label_skill.startsWith("escurel:"))return e.label_skill;return"Run"}function jn(i){let r=new Map,e=[];for(let t of i){let n=typeof t.run_id=="string"&&t.run_id.trim()?t.run_id.trim():void 0;if(!n)continue;let s=r.get(n);s?s.push(t):(r.set(n,[t]),e.push(n))}return e.map(t=>{let n=r.get(t),s=n[0];return{runId:t,shortId:zr(t),title:Kn(n,t),status:de(Br(n)),...s.at?{at:s.at}:{}}})}var Ma=new Set(["tool_call","tool_result","message","error","command"]);function Fa(i){return typeof i=="string"&&Ma.has(i)?i:"message"}function La(i){let r=atob(i),e=Uint8Array.from(r,t=>t.charCodeAt(0));return new TextDecoder("utf-8").decode(e)}function Ba(i){let r=i.split(/\r?\n/).filter(t=>t.trim().length>0),e;return r.map((t,n)=>{let s={};try{let g=JSON.parse(t);g&&typeof g=="object"&&!Array.isArray(g)&&(s=g)}catch{return{i:n,kind:"message",attempt:1,summary:t.slice(0,200)}}let a=typeof s.at_ms=="number"?s.at_ms:void 0;a!==void 0&&e===void 0&&(e=a);let d=a!==void 0&&e!==void 0?Math.max(0,a-e):void 0,l=typeof s.name=="string"?s.name:typeof s.tool=="string"?s.tool:void 0,u=typeof s.summary=="string"?s.summary:typeof s.text=="string"?s.text:t.slice(0,200);return{i:n,kind:Fa(s.kind),attempt:typeof s.attempt=="number"&&s.attempt>=1?s.attempt:1,...l?{name:l}:{},...typeof s.digest=="string"?{digest:s.digest}:{},summary:u,...d!==void 0?{offsetMs:d}:{}}})}function Gn(i,r){return r==="failed"||r==="dead_letter"||r==="error"?"failed":i==="run"?"run":i==="event"?"event":"neutral"}function Da(i){switch(i.trim().toLowerCase()){case"running":return[{action:"cancel",label:"Cancel run",hint:"Stops the run. Work already done is kept.",enabled:!0}];case"planned":return[{action:"approve",label:"Approve plan",hint:"Runs the plan the agent wrote.",enabled:!0}];case"failed":return[{action:"retry",label:"Retry",hint:"Starts a new run. This attempt stays in history.",enabled:!0}];case"dead_letter":return[{action:"retry",label:"Retry",hint:"Starts a new run. This attempt stays in history.",enabled:!0},{action:"requeue",label:"Requeue",hint:"Puts the original event back in the queue.",enabled:!0}];case"cancelled":return[{action:"retry",label:"Retry",hint:"Starts a new run. This attempt stays in history.",enabled:!0}];default:return[]}}function za(i){for(let r of i){let e=r.provenance?.manual;if(typeof e?.harness=="string"&&e.harness.trim())return e.harness.trim()}}function Oa(i,r){if(typeof i?.skill=="string"&&i.skill.trim()&&!i.skill.startsWith("escurel:"))return i.skill.trim();for(let e of r){let t=e.provenance?.runner;if(typeof t?.skill=="string"&&t.skill.trim()&&!t.skill.startsWith("escurel:"))return t.skill.trim()}for(let e of r)if(e.label_skill&&!e.label_skill.startsWith("escurel:"))return e.label_skill}function Na(i,r,e,t=[]){let n=e.find(v=>v.id===i&&v.type==="run"),s=Un(n,r),a=Oa(n,r),d=s.harness??za(r),l=se(t),u=gi({status:s.status,harness:d,heldBy:l.harnesses.length?{harnesses:l.harnesses}:void 0}),g=s.startedAt??Z(r.find(v=>v.title==="run-started")?.at)??Z(n?.at)??s.attempts[0]?.startedAt,p=s.finishedAt??Z(r.find(v=>v.title==="run-finished")?.at);return{...s,runId:i,...a?{skill:a}:{},...d?{harness:d}:{},...g?{startedAt:g}:{},...p?{finishedAt:p}:{},controls:Da(s.status),...u?{steer:u}:{}}}function Qn(i){return i==="run"?"run":i==="changeset"?"changeset":i==="draft"?"draft":"event"}function Ha(i,r,e){return i==="run"?{open:"run",runId:r.id}:i==="draft"?{open:"review",draftId:r.id}:i==="changeset"?{open:"review",changesetId:r.id}:{open:"thread",rootEventId:e}}var Yn={event:"Event",run:"Run",changeset:"Changeset",draft:"Draft"};function qa(i,r,e,t){return typeof r.title=="string"&&r.title.trim()?r.title:i==="run"?`${e??"Run"} \xB7 ${zr(r.id)}`:t?B(t):i==="event"?r.id:`${Yn[i]} \xB7 ${zr(r.id)}`}function Va(i,r,e=new Set){let t=new Map;for(let w of r)t.set(w.id,w);let n=new Map;for(let w of r){let C=w.parent&&t.has(w.parent)?w.parent:null;if(C){let P=n.get(C)??[];P.push(w.id),n.set(C,P)}}let s=new Map,a=(w,C=new Set)=>{if(s.has(w))return s.get(w);if(C.has(w))return 0;C.add(w);let P=t.get(w)?.parent,q=P&&t.has(P)?a(P,C)+1:0;return s.set(w,q),q},d=w=>{let C=new Set([w]),P=t.get(w)?.parent;for(;P&&t.has(P)&&!C.has(P);){if(e.has(P))return!0;C.add(P),P=t.get(P)?.parent}return!1},l=w=>{let C=t.get(w);if(!C||Qn(C.type)!=="run")return;let P=(C.state??"").toLowerCase();if(P==="running")return"claimed";if(["processed","done","succeeded","failed","dead_letter","cancelled"].includes(P))return"processed"},u=r.map(w=>{let C=Qn(w.type),P=w.parent&&t.has(w.parent)?w.parent:null,q=n.get(w.id)??[],V=typeof w.skill=="string"?w.skill:void 0,j=[w.produced_instance,w.instance_page_id,w.target_page_id].find(Ke=>typeof Ke=="string"&&Ke.trim()!==""),pe=qa(C,w,V,j),ie=[];V&&!pe.startsWith(V)&&ie.push(V);let Qe=X(w.at??w.started_at??w.created_at);Qe&&ie.push(Qe);let ue=w.state??null;if(C==="event"&&(!ue||["inbox","waiting","queued"].includes(ue.toLowerCase()))){let Ke=q.map(l).filter(ds=>!!ds);Ke.includes("processed")?ue="processed":Ke.includes("claimed")&&(ue="claimed")}return{id:w.id,kind:C,parent:P,children:q,state:ue,tone:Gn(C,ue),title:pe,meta:ie,...V?{skill:V}:{},...j?{pageId:j}:{},...C==="run"?{runId:w.id}:{},chips:ue?[{text:de(ue),tone:Gn(C,ue)}]:[],target:Ha(C,w,i),collapsible:q.length>0}}),g=new Map;for(let w of u){let C=a(w.id),P=g.get(C)??[];P.push(w),g.set(C,P)}let p=[...g.keys()].sort((w,C)=>w-C),v=220,m=48,b=96,x=24,D=32,k=48,M=[],A=new Map,T=[],O=k+b;for(let w of p){let C=g.get(w)??[],P=D+w*(v+m),q=[...new Set(C.map(j=>Yn[j.kind]))].join(" / ");C.some(j=>!d(j.id))&&T.push({label:q,x:P});let V=0;C.forEach(j=>{let pe=d(j.id),ie=k+V*(b+x);pe||(V+=1);let Qe={id:j.id,column:w,x:P,y:ie,width:v,height:b,hidden:pe};M.push(Qe),A.set(j.id,Qe),!pe&&ie+b>O&&(O=ie+b)})}let U=[];for(let w of u){if(!w.parent)continue;let C=A.get(w.parent),P=A.get(w.id);if(!C||!P||P.hidden)continue;let q=C.x+C.width,V=C.y+C.height/2,j=P.x,pe=P.y+P.height/2,ie=(q+j)/2;U.push({from:C.id,to:P.id,path:`M ${q} ${V} C ${ie} ${V}, ${ie} ${pe}, ${j} ${pe}`,style:w.kind==="draft"?"promoted":"solid"})}let Le={};for(let w of u){let C=a(w.id),P=g.get(C)??[],q=P.findIndex(j=>j.id===w.id),V={};w.parent&&(V.back=w.parent),w.children[0]&&!e.has(w.id)&&(V.next=w.children[0]),q>0&&P[q-1]&&(V.up=P[q-1].id),q>=0&&q+1<P.length&&P[q+1]&&(V.down=P[q+1].id),Le[w.id]=V}let E=Math.max(420,D*2+p.length*v+Math.max(0,p.length-1)*m),Te=M[0]?.id??i,Be={rootEventId:i,nodes:u,columns:T.map(w=>w.label),loadingMore:!1},pt={nodes:M,wires:U,bounds:{width:E,height:Math.max(220,O+32)},columnHeaders:T,lanes:[{index:0,y:k,height:Math.max(b,O-k)}]};return{view:Be,layout:pt,focus:{first:Te,steps:Le}}}var z=class extends R{constructor(){super(...arguments);this.initialRunId="";this.hideHeader=!1;this.recentRuns=[];this.runFilter="";this.runnerPaused=!1;this.subTab="detail";this.loading=!1;this.discovered=!1;this.runIdInput="";this.runtimes=[];this.skills=[];this.triggerOpen=!1;this.runnerActionPending=!1;this.loadGeneration=0;this.refreshing=!1;this.collapsed=new Set}static{this.styles=[F,I`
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
        min-width: 220px;
        padding: 10px 12px;
        border-radius: 8px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-editor-background);
        box-shadow: 0 8px 24px rgba(15, 23, 42, 0.14);
        display: flex;
        flex-direction: column;
        gap: 6px;
      }

      .runner-popover-harnesses {
        display: flex;
        flex-wrap: wrap;
        gap: 4px;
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
      }

      .lineage-node strong {
        font-weight: 600;
      }

      .lineage-node.done,
      .lineage-node.processed {
        border-color: color-mix(in srgb, var(--vscode-charts-green) 45%, transparent);
      }

      .lineage-node.failed,
      .lineage-node.dead_letter {
        border-color: color-mix(in srgb, var(--vscode-errorForeground) 45%, transparent);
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
    `]}willUpdate(e){e.has("initialRunId")&&this.initialRunId&&this.runIdInput!==this.initialRunId&&(this.runIdInput=this.initialRunId)}updated(e){this.transport&&(e.has("transport")||e.has("initialRunId"))&&(this.initialRunId?queueMicrotask(()=>void this.loadRun(this.initialRunId)):e.has("transport")&&queueMicrotask(()=>void this.discoverRuns()))}reportError(e){this.error=e}async fetchRecentEvents(){let e={events:[],has_more:!1},t=this.transport?.listEvents?await this.transport.listEvents({label_skill:"escurel:run",newest_first:!0,limit:25}).catch(()=>e):e;return t.events?.length||!this.transport?.listInbox?t.events??[]:(await this.transport.listInbox({limit:25}).catch(()=>e)).events??[]}async refreshLive(){if(!this.transport||this.loading||this.refreshing)return;let e=this.runView?.runId;if(!e){this.recentRuns.length===0&&!this.runIdInput.trim()&&await this.discoverRuns();return}this.refreshing=!0;try{let t=await this.fetchRecentEvents();t.length&&(this.recentRuns=jn(t)),await this.loadRun(e,{inPlace:!0})}finally{this.refreshing=!1}}async discoverRuns(){if(this.transport){this.loading=!0,this.error=void 0;try{let[e,t]=await Promise.all([this.transport.listRuntimes?this.transport.listRuntimes().catch(()=>({runtimes:[]})):Promise.resolve({runtimes:[]}),this.transport.listSkills().catch(()=>[])]);this.runtimes=e.runtimes??[],this.skills=t,this.recentRuns=jn(await this.fetchRecentEvents()),this.discovered=!0;let n=this.recentRuns[0]?.runId;n?(this.runIdInput=n,await this.loadRun(n)):(this.runView=void 0,this.threadView=void 0,this.threadLayout=void 0,this.threadFocus=void 0,this.transcript=void 0,this.cachedTranscript=void 0)}catch(e){this.error=e instanceof Error?e.message:String(e),this.discovered=!0}finally{this.loading=!1}}}async fetchTranscriptState(e){if(!this.transport?.fetchRunTranscript)return{status:"absent",message:"Transcripts are not exposed by this server."};try{let t=await this.transport.fetchRunTranscript(e);if(t?.blob?.bytes_base64){let n=La(t.blob.bytes_base64);return{status:"ready",records:Ba(n)}}return{status:"absent",message:"No transcript stored for this run."}}catch(t){let n=K(t),s=(t instanceof Ee?t.code:void 0)??n;return s.includes("transcript_absent")?{status:"absent",message:"No transcript stored for this run."}:s.includes("transcript_expired")?{status:"expired",message:"This run transcript is past its retention window."}:s.includes("run_not_found")?{status:"not-found",message:"Transcript unavailable for this run."}:{status:"error",message:n}}}async loadRun(e,t={}){let n=e.trim();if(!this.transport||!n)return;let s=t.inPlace===!0,a=s?this.loadGeneration:++this.loadGeneration;s||(this.loading=!0,this.error=void 0,this.runIdInput=n,this.cachedTranscript=void 0,this.runView=void 0,this.threadView=void 0,this.threadLayout=void 0,this.threadFocus=void 0,this.transcript=void 0,this.rootEventId=void 0,this.runPageId=void 0,this.lineage=void 0,this.collapsed=new Set,this.steerReplyState=void 0);try{let[d,l]=await Promise.all([this.transport.listEvents?.({run_id:n})??Promise.resolve({events:[],has_more:!1}),this.transport.listRuntimes?this.transport.listRuntimes().catch(()=>({runtimes:this.runtimes})):Promise.resolve({runtimes:this.runtimes})]);if(a!==this.loadGeneration)return;this.runtimes=l.runtimes??this.runtimes;let u=d.events.find(T=>T.root_event_id)?.root_event_id??d.events[0]?.event_id;this.rootEventId=u;let g=d.events.find(T=>T.title==="run-started")??d.events[0];this.runPageId=g?.instance_page_id??d.events.find(T=>T.instance_page_id)?.instance_page_id??void 0;let p=u&&this.transport.listLineage?await this.transport.listLineage({root_event_id:u}).catch(()=>({root_event_id:u,nodes:[]})):{root_event_id:u??n,nodes:[]};if(a!==this.loadGeneration)return;let v=this.transport.getRunToolCalls?await this.transport.getRunToolCalls({run_id:n,limit:100}).catch(()=>({run_id:n,calls:[],next_after:null})):{run_id:n,calls:[],next_after:null};if(a!==this.loadGeneration)return;let m=Na(n,d.events,p.nodes??[],this.runtimes),b=s?this.runView:void 0,x=Dr(b?{...m,calls:b.calls,nextAfter:b.nextAfter}:m,v);this.runView=x,this.lineage=u&&p.nodes?.length?{rootEventId:u,nodes:p.nodes}:void 0,this.layoutThread();let D=Kn(d.events,n),k=D!=="Run"?D:x.skill??D,M=de(x.status);if(this.recentRuns=this.recentRuns.map(T=>T.runId===n?{...T,title:k,status:M}:T),s&&this.cachedTranscript?.status==="ready"&&x.status!=="running")return;let A=await this.fetchTranscriptState(n);if(a!==this.loadGeneration)return;this.cachedTranscript=A,this.transcript=A,this.discovered=!0}catch(d){if(a!==this.loadGeneration||s)return;this.error=K(d)}finally{a===this.loadGeneration&&(this.loading=!1)}}layoutThread(){let e=this.lineage?Va(this.lineage.rootEventId,this.lineage.nodes,this.collapsed):void 0;this.threadView=e?.view,this.threadLayout=e?.layout,this.threadFocus=e?.focus}askHost(e,t,n){this.dispatchEvent(new CustomEvent(e,{detail:t,bubbles:!0,composed:!0,cancelable:!0}))&&(this.controlBanner={tone:"warn",text:`This view cannot open it here. ${n}`})}openPage(e){e&&this.askHost("escurel-open-page",{pageId:e},`Page: ${e}`)}openDraft(e){this.askHost("escurel-review-draft",{draftId:e},`Draft: ${e}`)}viewSkill(e){e&&this.askHost("escurel-view-skill",{skill:e},`Skill: ${e}`)}async loadMoreCalls(e){let t=this.runView;if(!t||!this.transport?.getRunToolCalls)return;let n=this.loadGeneration;try{let s=await this.transport.getRunToolCalls({run_id:t.runId,limit:100,after:e});n===this.loadGeneration&&this.runView&&(this.runView=Dr(this.runView,s))}catch(s){if(n!==this.loadGeneration||!this.runView)return;this.controlBanner={tone:"error",text:`Could not load more steps: ${K(s)}`},this.runView={...this.runView}}}async handleThreadMessage(e){let t="nodeId"in e?this.threadView?.nodes.find(n=>n.id===e.nodeId):void 0;switch(e.type){case"toggle-collapse":this.collapsed.delete(e.nodeId)||this.collapsed.add(e.nodeId),this.layoutThread();return;case"expand-all":this.collapsed.clear(),this.layoutThread();return;case"open-node":if(!t)return;t.target.open==="run"?await this.showRun(t.target.runId):t.target.open==="review"&&t.target.draftId?this.openDraft(t.target.draftId):this.openPage(t.pageId);return;case"open-link":e.link==="skill"?this.viewSkill(t?.skill):e.link==="page"?this.openPage(t?.pageId):e.link==="run"&&t?.runId?await this.showRun(t.runId):e.link==="review"&&t?.kind==="draft"&&this.openDraft(t.id);return;case"view-skill":this.viewSkill(e.skill);return;case"open-wikilink":this.askHost("escurel-wikilink",{wikilink:e.wikilink},`Link: ${e.wikilink}`);return;case"start-skill":this.triggerOpen=!0;return;case"promote":case"discard":e.draftId&&this.openDraft(e.draftId);return;case"run-control":e.runId&&await this.handleRunMessage({type:"run-control",action:e.action,runId:e.runId});return;case"refresh":await this.refreshLive();return;case"ready":case"select-node":return;default:}}async showRun(e){this.subTab="detail",this.runView?.runId!==e&&await this.loadRun(e)}async dispatchControl(e){return this.transport?this.transport.sendRunControl?this.transport.sendRunControl(e):kt(this.transport,e):{kind:"refused",message:"No transport connected."}}async runTenantControl(e){if(!this.runnerActionPending){this.runnerActionPending=!0,this.controlBanner=void 0;try{let t=await this.dispatchControl({action:e});t.kind==="refused"?this.controlBanner={tone:"error",text:t.message}:t.kind==="result"?(this.runnerPaused=e==="pause",this.controlBanner={tone:"ok",text:nt(t.result)}):t.kind==="timeout"&&(this.runnerPaused=e==="pause",this.controlBanner={tone:"warn",text:t.lookupFailed?"Control sent, but the answer could not be read.":"Control sent. Waiting for runner to act."})}finally{this.runnerActionPending=!1}}}async handleRunMessage(e){if(!(!e||typeof e!="object"))switch(e.type){case"load-transcript":{if(this.cachedTranscript&&this.cachedTranscript.status!=="error")this.transcript={...this.cachedTranscript};else if(this.runIdInput.trim()){let t=await this.fetchTranscriptState(this.runIdInput.trim());this.cachedTranscript=t,this.transcript=t}else this.transcript={status:"absent",message:"No run selected."};return}case"open-thread":this.subTab="thread";return;case"open-page":this.openPage(e.pageId);return;case"open-produced":this.openPage(this.runView?.producedPageId);return;case"open-output":{let t=this.runView?.calls.find(n=>n.seq===e.seq)?.output;t?.draftId?this.openDraft(t.draftId):this.openPage(t?.branch?t.basePageId:t?.pageId);return}case"view-skill":this.viewSkill(e.skill);return;case"propose-skill-improvement":{let t=this.runView?.skill;t&&this.askHost("escurel-propose-skill-improvement",{skill:t,runId:this.runView.runId},`Skill: ${t}`);return}case"load-more-calls":await this.loadMoreCalls(e.after);return;case"ready":return;case"refresh":this.runIdInput.trim()?await this.loadRun(this.runIdInput.trim()):await this.discoverRuns();return;case"copy-run-id":this.runIdInput&&await navigator.clipboard?.writeText(this.runIdInput).catch(()=>{});return;case"copy-trace-id":await navigator.clipboard?.writeText(e.traceId).catch(()=>{});return;case"steer":{let t=this.runView?.runId??this.runIdInput.trim();if(!t)return;let n=await this.dispatchControl({action:"inject",runId:t,text:e.text}),s=fi(n);this.steerReplyState=s,this.controlBanner={tone:s.sent?"ok":"error",text:s.message};return}case"run-control":{let t=e.runId||this.runView?.runId||this.runIdInput.trim();if(e.action==="approve"){if(!this.transport?.captureEvent){this.controlBanner={tone:"error",text:"This transport does not support approving plans."};return}let a=this.runView?.skill;if(!a||a.startsWith("escurel:")){this.controlBanner={tone:"error",text:"Cannot approve plan: skill name is unavailable for this run."};return}if(!t){this.controlBanner={tone:"error",text:"Cannot approve plan: run id is unavailable."};return}try{let d=mi({skill:a,...this.runPageId?{pageId:this.runPageId}:{},planRunId:t,...this.runView?.harness?{harness:this.runView.harness}:{}}),l=await this.transport.captureEvent(d);this.controlBanner={tone:"ok",text:`Plan approved; queued event ${l.event_id}.`,...l.run_id?{newRunId:l.run_id}:{}},this.runIdInput.trim()&&await this.loadRun(this.runIdInput.trim())}catch(d){this.controlBanner={tone:"error",text:d instanceof Error?d.message:String(d)}}return}let n;if(e.action==="cancel"&&t)n={action:"cancel",runId:t};else if(e.action==="retry"&&t)n={action:"retry",runId:t};else if(e.action==="requeue"){let a=this.rootEventId;if(!a){this.controlBanner={tone:"error",text:"Cannot requeue: root event ID is unavailable for this run."};return}n={action:"requeue",eventId:a}}if(!n)return;let s=await this.dispatchControl(n);s.kind==="refused"?this.controlBanner={tone:"error",text:s.message}:s.kind==="result"?(this.controlBanner={tone:s.result.outcome==="refused"?"error":"ok",text:nt(s.result),...s.result.newRunId?{newRunId:s.result.newRunId}:{}},this.runIdInput.trim()&&await this.loadRun(this.runIdInput.trim())):s.kind==="timeout"&&(this.controlBanner={tone:"warn",text:s.lookupFailed?"Request sent, but the answer could not be read.":"Request sent. The runner acts on it as it polls."});return}default:}}render(){let e=!this.loading&&!this.runView&&this.discovered,t=!!(this.threadView&&this.threadLayout&&this.threadFocus),n=se(this.runtimes),s=n.onlineCount>0,a=this.runFilter.trim().toLowerCase(),d=a?this.recentRuns.filter(p=>p.title.toLowerCase().includes(a)||p.runId.toLowerCase().includes(a)||p.status.toLowerCase().includes(a)):this.recentRuns,l=this.threadView&&this.threadView.nodes.length>0&&this.threadView.nodes.length<=4?this.threadView.nodes:[],u=this.loading||this.runnerActionPending,g=this.runnerActionPending?this.runnerPaused?"Resuming runner\u2026":"Pausing runner\u2026":`Loading run ${this.runIdInput||""}\u2026`.trim();return o`
      ${u?o`<div class="escurel-progress-bar" role="progressbar" aria-label=${g}></div>`:c}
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
            ${n.onlineRunners.length?n.onlineRunners.map(p=>o`<span class="muted">${p.runner_id}</span>`):o`<span class="muted">No active local or external runner connected.</span>`}
            ${n.harnesses.length?o`<div class="runner-popover-harnesses">
                  ${n.harnesses.map(p=>o`<span class="badge accent">${p.name}</span>`)}
                </div>`:c}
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
            data-subtab="thread"
            aria-pressed=${this.subTab==="thread"?"true":"false"}
            @click=${()=>{this.subTab="thread";let p=this.runIdInput.trim();p&&p!==this.runView?.runId&&!this.loading&&this.loadRun(p)}}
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
            @input=${p=>{this.runFilter=p.target.value}}
            @keydown=${p=>{p.key==="Enter"&&this.runFilter.trim()&&this.loadRun(this.runFilter.trim())}}
          />
          <div class="run-list">
            ${d.map(p=>o`<button
                type="button"
                class="run-list-item"
                data-run-id=${p.runId}
                title=${p.runId}
                aria-pressed=${this.runIdInput===p.runId?"true":"false"}
                @click=${()=>void this.loadRun(p.runId)}
              >
                <span class="run-list-item-top">
                  <span class="run-list-title">${p.title}</span>
                  <span class="badge">${p.status}</span>
                </span>
                <span class="run-list-meta" title=${p.at?X(p.at):p.runId}>${p.at?Me(p.at):p.shortId}</span>
              </button>`)}
            ${!d.length&&!this.loading?o`<span class="muted run-list-empty">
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
                    </div>`:c}
                ${this.error?o`<div class="error-box">${this.error}</div>`:c}
                ${this.loading?o`<div class="muted">Loading run ${this.runIdInput}…</div>`:c}
              </div>`:c}
          ${e?o`<div class="runs-detail-measure">
                <div class="empty-state" role="status">
                  No runs recorded yet. Click + Run Skill or paste a Run ID on the left.
                </div>
              </div>`:this.subTab==="detail"?this.runView?o`<div class="runs-detail-measure">
                    ${l.length?o`<div class="lineage-strip" aria-label="Lineage">
                          <span class="lineage-strip-label">Lineage:</span>
                          ${l.map((p,v)=>o`
                              ${v>0?o`<span class="muted" aria-hidden="true">→</span>`:c}
                              <span class=${`lineage-node ${p.state??""}`}>
                                <strong>${p.title}</strong>
                                ${p.chips[0]?o`<span class="muted">${p.chips[0].text}</span>`:c}
                              </span>
                            `)}
                        </div>`:c}
                    <escurel-run-detail
                      .view=${this.runView}
                      .transcript=${this.transcript}
                      .steerReply=${this.steerReplyState}
                      @escurel-message=${p=>void this.handleRunMessage(p.detail)}
                    ></escurel-run-detail>
                  </div>`:c:t?o`<escurel-thread-canvas
                    .view=${this.threadView}
                    .layout=${this.threadLayout}
                    .focus=${this.threadFocus}
                    @escurel-message=${p=>void this.handleThreadMessage(p.detail)}
                  ></escurel-thread-canvas>`:o`<div class="runs-detail-measure">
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
        @escurel-triggered=${p=>{this.controlBanner={tone:"ok",text:`Queued event ${p.detail.eventId}.`,...p.detail.runId?{newRunId:p.detail.runId}:{}}}}
      ></escurel-trigger-dialog>
    `}};h([y({attribute:!1})],z.prototype,"transport",2),h([y({type:String})],z.prototype,"initialRunId",2),h([y({type:Boolean})],z.prototype,"hideHeader",2),h([f()],z.prototype,"recentRuns",2),h([f()],z.prototype,"runFilter",2),h([f()],z.prototype,"runnerPaused",2),h([f()],z.prototype,"runView",2),h([f()],z.prototype,"transcript",2),h([f()],z.prototype,"threadView",2),h([f()],z.prototype,"threadLayout",2),h([f()],z.prototype,"threadFocus",2),h([f()],z.prototype,"subTab",2),h([f()],z.prototype,"loading",2),h([f()],z.prototype,"discovered",2),h([f()],z.prototype,"error",2),h([f()],z.prototype,"runIdInput",2),h([f()],z.prototype,"rootEventId",2),h([f()],z.prototype,"runPageId",2),h([f()],z.prototype,"runtimes",2),h([f()],z.prototype,"skills",2),h([f()],z.prototype,"controlBanner",2),h([f()],z.prototype,"steerReplyState",2),h([f()],z.prototype,"triggerOpen",2),h([f()],z.prototype,"runnerActionPending",2);customElements.get("escurel-runs-panel")||customElements.define("escurel-runs-panel",z);function Wa(i){return i.map((r,e)=>{let t=r.metadata??{},n=typeof t.run_id=="string"?t.run_id:void 0;return r.role==="assistant"?{kind:"assistant",key:r.msg_id??`row-${e}`,text:r.content,ts:r.ts,status:"ok",...n?{runId:n}:{},drafts:[]}:{kind:"user",key:r.msg_id??`row-${e}`,text:r.content,ts:r.ts}})}var be=class extends R{constructor(){super(...arguments);this.channel="#supply-chain";this.channels=["#supply-chain","#ops","#general"];this.messages=[];this.sending=!1;this.newChatCounter=1}static{this.styles=[F,I`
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
    `]}updated(e){(e.has("transport")||e.has("channel"))&&this.transport&&queueMicrotask(()=>void this.loadMessages())}async loadMessages(){if(this.transport?.listMessages){this.error=void 0;try{let e=await this.transport.listMessages({chat_group_id:this.channel,limit:100,direction:"asc"});this.messages=e.messages??[]}catch(e){this.error=e instanceof Error?e.message:String(e)}}}async sendMessage(e){let t=e.trim();if(!(!t||!this.transport?.appendMessage||this.sending)){this.sending=!0,this.error=void 0;try{await this.transport.appendMessage({chat_group_id:this.channel,role:"user",content:t}),await this.loadMessages()}catch(n){this.error=n instanceof Error?n.message:String(n)}finally{this.sending=!1}}}async handleChatMessage(e){if(!(!e||typeof e!="object"))switch(e.type){case"send":await this.sendMessage(e.text);return;case"open-conversation":this.channels.includes(e.key)&&(this.channel=e.key);return;case"new-chat":{let t=`#chat-${this.newChatCounter++}`;this.channels=[...this.channels,t],this.messages=[],this.channel=t;return}case"show-run":{let t=this.buildChatState().rows.find(n=>n.key===e.key);t?.kind==="assistant"&&t.runId&&this.dispatchEvent(new CustomEvent("escurel-open-run",{detail:{runId:t.runId},bubbles:!0,composed:!0}));return}case"open-wikilink":this.dispatchEvent(new CustomEvent("escurel-wikilink",{detail:e.wikilink,bubbles:!0,composed:!0}));return;case"review-draft":this.dispatchEvent(new CustomEvent("escurel-review-draft",{detail:{key:e.key,index:e.index},bubbles:!0,composed:!0}));return;default:return}}buildChatState(){return{status:"ready",recent:this.channels.map(e=>({key:e,title:e,when:""})),current:{key:this.channel,title:this.channel},rows:Wa(this.messages),focus:[],canSend:!this.sending}}render(){return o`
      ${this.error?o`<div class="error-box">${this.error}</div>`:c}
      <div class="chat-host">
        <escurel-chat
          .state=${this.buildChatState()}
          @escurel-message=${e=>void this.handleChatMessage(e.detail)}
        ></escurel-chat>
      </div>
    `}};h([y({attribute:!1})],be.prototype,"transport",2),h([y({type:String})],be.prototype,"channel",2),h([y({type:Array})],be.prototype,"channels",2),h([f()],be.prototype,"messages",2),h([f()],be.prototype,"sending",2),h([f()],be.prototype,"error",2);customElements.get("escurel-chat-panel")||customElements.define("escurel-chat-panel",be);var Xn=600;function ce(i){return typeof i=="string"?ge(i,Xn).trim():""}function Or(i){let r=(i.body??"").trim();if(i.label_skill!=="escurel:run")return r==="{}"||r==="[]"||r==="null"?"":ge(r,Xn);let e=Qt(i);switch(i.title){case"run-started":return"Run started.";case"run-attempt":{let t=ce(e.outcome)||"ended",n=Ot(e.started_at,e.ended_at),s=ce(e.error);return`Attempt ${typeof e.attempt=="number"?e.attempt:"?"} ${t}${n?` after ${n}`:""}${s?`: ${s}`:"."}`}case"run-finished":{let t=ce(e.status),n=ce(e.summary)||ce(e.reason)||ce(e.error);return[`Run ${t?de(t):"finished"}.`,n].filter(Boolean).join(" ")}case"run-progress":{let t=Array.isArray(e.plan)?e.plan:[],n=t.filter(s=>s?.status==="completed").length;return t.length?`Progress: ${n} of ${t.length} steps done.`:"The agent reported progress."}case"run-inject":return ce(e.text)?`Message to the agent: ${ce(e.text)}`:"A message was sent to the agent.";default:return ce(e.summary)||ce(e.reason)}}function Nr(i){let r=(i.body??"").trim();return r.startsWith("{")&&r!=="{}"}var Ua=["summary","message","text","body","description","title","reason"];function Yt(i){return i.replace(/```[\s\S]*?```/g," ").replace(/^\s*---\s*[\s\S]*?\s*---\s*/," ").replace(/---\s*(?:title|name|id|skill|kind)\s*:[\s\S]*?---\s*/gi," ").replace(/\[\[[^\]|#]+::[^\]|#]+(?:#[^\]|]*)?\|([^\]]+)\]\]/g,"$1").replace(/\[\[[^\]|#]+::([^\]|#]+)(?:#[^\]|]*)?\]\]/g,(r,e)=>String(e).replace(/[_-]+/g," ").trim()).replace(/`([^`]*)`/g,"$1").replace(/^\s*#{1,6}\s+/gm,"").replace(/[*_~>|]+/g," ").replace(/\[([^\]]+)\]\([^)]*\)/g,"$1").replace(/\s+/g," ").trim()}function qr(i){let r=(i.body??"").trim();if(!r)return"";if(i.mime==="application/json"||r.startsWith("{")||r.startsWith("["))try{let t=JSON.parse(r);if(t&&typeof t=="object"&&!Array.isArray(t)){let n=t,s=[];for(let a of Ua){let d=n[a];typeof d=="string"&&d.trim()&&s.push(d.trim())}return Yt(s.join(" "))}return""}catch{}return Yt(r)}function es(i){let r=Yt(i.title??""),e=qr(i).slice(0,240).trim();return[r,e].filter(Boolean).join(" ").replace(/\s+/g," ").trim().slice(0,320).trim()}function Ge(i,r=280){let e=qr(i);return e?e.length>r?`${e.slice(0,r-1).trimEnd()}\u2026`:e:""}function Vr(i){let r=[],e=new Set,t=/\[\[([^\]|#]+::[^\]|#]+)(?:#[^\]|]*)?(?:\|[^\]]*)?\]\]/g,n;for(;(n=t.exec(i))!==null;){let s=n[1].trim();!s||e.has(s)||(e.add(s),r.push(s))}return r}function ts(i){if(i.source!=="ingest")return;let r=i.provenance;if(!r||typeof r!="object")return;let e=r.blob_id;if(typeof e!="string")return;let t=e.replace(/^sha256:/i,"").trim().toLowerCase();if(!/^[0-9a-f]{12,}$/.test(t))return;let n=(i.label_skill??"").trim()||"document";if(!n.startsWith("escurel:"))return`markdown/instances/${n}/doc-${t.slice(0,12)}.md`}function Jn(i){return i==="escurel"||i.startsWith("escurel:")||i.startsWith("escurel-")}function Xt(i){return i.replace(/\.md$/i,"").replace(/[_-]+/g," ").replace(/\s+/g," ").trim().replace(/\b\w/g,r=>r.toUpperCase())}function ja(i){let r=i.frontmatter_excerpt;if(r&&typeof r=="object"){if(typeof r.title=="string"&&r.title.trim())return r.title.trim();if(typeof r.name=="string"&&r.name.trim())return r.name.trim()}return i.slug&&i.slug.trim()?Xt(i.slug):Xt(B(i.page_id)||Ce(i.page_id)||i.page_id)}var Ga=new Set(["the","and","for","from","with","this","that","into","have","been","will","about","after","before","under","over","between","across","during","until","against","sent","draft","review","check","all","are","but","not","was","were","has","had","can","may","one","two","per","via","new","old","now","our","your","its","their","der","die","das","und","f\xFCr","mit","von","auf","aus","bei","nach","\xFCber","eine","einer","eines","einem","einen","dem","den","des","ist","sind","wurde","wird"]);function Kt(i){let r=new Set;for(let e of i.toLowerCase().split(/[^a-z0-9äöüß]+/i))e.length<3||Ga.has(e)||/^20\d{2}$/.test(e)||/^q[1-4]$/.test(e)||r.add(e);return r}function Qa(i,r,e){let t=i.frontmatter_excerpt??{},n=Array.isArray(t.tags)?t.tags.join(" "):typeof t.tags=="string"?t.tags:"",s=typeof t.summary=="string"?t.summary:"",a=typeof t.statement=="string"?t.statement:"",d=typeof t.id=="string"?t.id:"";return[r,i.slug??"",d,n,s,a,e].join(" ")}function Zn(i,r){let e=0;for(let t of i)r.has(t)&&e++;return e}function rs(i,r,e){let n=[],s=new Set;for(let k of e?.wikilinkPages??[])!k.pageId||Jn(k.skill)||s.has(k.pageId)||(s.add(k.pageId),n.push({pageId:k.pageId,title:k.title.trim()||Xt(B(k.pageId)),skill:k.skill,snippet:"",reason:"Referenced in event",confidence:"high",source:"wikilink",score:10}));let a=new Map;for(let k of r){if(!k.page_id||k.page_kind==="skill"||Jn(k.skill)||s.has(k.page_id))continue;let M=Yt(k.snippet??""),A=a.get(k.page_id);if(!A)a.set(k.page_id,{hit:k,snippet:M});else{let T=k.score>A.hit.score?k:A.hit,O=k.score>A.hit.score?M||A.snippet:A.snippet||M;a.set(k.page_id,{hit:T,snippet:O})}}let d=[...a.values()].sort((k,M)=>M.hit.score-k.hit.score),l=e?.ingestDoc?.pageId,u=`${i.title??""} ${qr(i)}`,g=Kt(u),p=Kt(i.title??""),v=[];for(let{hit:k,snippet:M}of d){let A=ja(k),T=typeof k.similarity=="number"?k.similarity:void 0,O=!!(l&&k.page_id===l),U=Kt(Qa(k,A,M)),Le=Kt(`${A} ${k.slug??""}`),E=Zn(g,U),Te=Zn(p,Le),Be=T!==void 0&&T>=.45;if(!O&&!Be&&E<2&&Te<1)continue;let pt=v.length===0&&n.length===0,w=T!==void 0&&T>=.55||E>=3||pt&&(Be||Te>=1||E>=2);v.push({pageId:k.page_id,title:A,skill:k.skill,snippet:M,reason:O?"Uploaded document":pt&&w?"Best match":"Semantic match",confidence:O?"medium":w?"high":"medium",source:O?"ingest_doc":"semantic",score:k.score})}let m=e?.ingestDoc,b=!!(m&&v.some(k=>k.pageId===m.pageId)),x=!!(m&&!s.has(m.pageId)&&!b),D=Math.max(0,4-n.length-(x?1:0));for(let k of v){if(n.length>=4)break;s.has(k.pageId)||n.filter(M=>M.source==="semantic").length>=D&&k.source==="semantic"||(s.add(k.pageId),n.push(k))}return m&&!s.has(m.pageId)&&n.length<4&&(s.add(m.pageId),n.push({pageId:m.pageId,title:m.title.trim()||Xt(B(m.pageId)),skill:m.skill||"document",snippet:"",reason:"Uploaded document",confidence:n.length===0?"medium":"low",source:"ingest_doc",score:.1})),n.slice(0,4)}function Wr(i){let r=i.provenance?.triage_for_event_id;return typeof r=="string"&&r.trim()?r.trim():void 0}function Ka(i){let r=[],e=/markdown\/instances\/[a-zA-Z0-9_-]+\/[a-zA-Z0-9._-]+\.md/g,t;for(;(t=e.exec(i))!==null;)r.push({pageId:t[0],rationale:i.trim()});for(let n of Vr(i))r.push({wikilink:n,rationale:i.trim()});return r}function is(i,r,e){let t={helperEventId:i,...e.runId?{runId:e.runId}:{},mode:e.mode,...e.harness?{harness:e.harness}:{},status:"queued",steps:[],suggestedCandidates:[]},n=r.filter(d=>d.root_event_id===i||e.runId&&d.run_id===e.runId).slice().sort((d,l)=>(d.at??"").localeCompare(l.at??"")),s=new Set,a=d=>{for(let l of Ka(d)){let u=l.pageId??l.wikilink??"";!u||s.has(u)||(s.add(u),t.suggestedCandidates.push(l))}};for(let d of n){!t.runId&&d.run_id&&(t.runId=d.run_id);let l;if(d.body&&d.body.trim().startsWith("{"))try{let u=JSON.parse(d.body);u&&typeof u=="object"&&(l=u)}catch{}if(d.title==="run-started")t.status==="queued"&&(t.status="running");else if(d.title==="run-progress"){t.status==="queued"&&(t.status="running");let u=l?.plan;if(Array.isArray(u)){let g=[];for(let p of u){let v=typeof p=="string"?p.trim():p&&typeof p=="object"&&typeof p.step=="string"?p.step.trim():"";v&&(g.push(v),a(v))}g.length&&(t.steps=g)}}else if(d.title==="run-finished"){t.status="completed";let u=typeof l?.summary=="string"&&l.summary.trim()?l.summary.trim():d.body?.trim()||void 0;u&&(t.summary=u,a(u))}else if(d.title==="run-failed"){t.status="failed";let u=typeof l?.error=="string"&&l.error.trim()?l.error.trim():typeof l?.summary=="string"&&l.summary.trim()?l.summary.trim():d.body?.trim()||"Harness run failed.";t.summary=u}}return t}function ns(i,r){let e=r.skillId.trim();if(!e)throw new Error("A skill is required to ask a harness to triage this event.");let t=r.harness?.trim(),n=Ge(i,500),s=[`Triage unassigned inbox event \`${i.event_id}\`.`,i.title?`Title: ${i.title}`:"",`Original skill: ${i.label_skill||"unknown"}`,i.source?`Source: ${i.source}`:"",r.linkedDocPageId?`Linked uploaded document: \`${r.linkedDocPageId}\``:"",n?`Excerpt: ${n}`:"","","Search the knowledge base with `search` and `list_instances` to find the best matching target record.",r.mode==="plan"?"Report the top 1\u20133 candidate `markdown/instances/...md` page IDs and a one-line reason for each via `report_progress`. Do not modify or assign the event yet.":`Call \`assign_event\` with \`event_id: "${i.event_id}"\` and the best matching \`instance_page_id\` (or create a new record first if none exists).`].filter((a,d,l)=>a!==""||d>0&&l[d-1]!=="");return{label_skill:e,source:"workbench",mime:"text/plain",title:`Triage: ${i.title||i.event_id}`,body:s.join(`
`).trim(),provenance:{manual:{mode:r.mode,...t?{harness:t}:{}},triage_for_event_id:i.event_id}}}function ss(i,r){let e=Ge(i,500);return[`Please triage unassigned Escurel inbox event \`${i.event_id}\`.`,i.title?`- Title: ${i.title}`:"",`- Skill: ${i.label_skill||"unknown"}`,i.source?`- Source: ${i.source}`:"",r?`- Uploaded document: \`${r}\``:"",e?`- Excerpt: ${e}`:"","","Use `search` (and `list_instances` if needed) to find the best matching record, confirm it briefly, and assign it with `assign_event` (`event_id`, `instance_page_id`). If no suitable record exists, suggest creating one first."].filter((n,s,a)=>n!==""||s>0&&a[s-1]!=="").join(`
`).trim()}function Ya(i){return i.toLowerCase().replace(/ä/g,"ae").replace(/ö/g,"oe").replace(/ü/g,"ue").replace(/ß/g,"ss").normalize("NFD").replace(/[\u0300-\u036f]/g,"").replace(/[^a-z0-9]+/g,"-").replace(/^-+|-+$/g,"").slice(0,64).replace(/-+$/g,"")||`record-${Date.now()}`}function Hr(i){return/^[a-zA-Z0-9._-]+$/.test(i)?i:JSON.stringify(i)}function os(i,r){let e=r.title.trim()||r.event.title?.trim()||"Untitled record",t=Ya(e),n=`markdown/instances/${i.id}/${t}.md`,s=new Set(i.required_frontmatter??[]),a=new Map((i.fields??[]).map(m=>[m.name,m])),d=r.fieldValues??{},l=["---","kind: instance",`id: ${Hr(t)}`,`skill: ${Hr(i.id)}`],u=new Set(["kind","id","skill"]),g=(m,b)=>{u.has(m)||!b.trim()||(u.add(m),l.push(`${m}: ${Hr(b.trim())}`))};s.has("name")||!s.has("title")&&a.has("name")&&!a.has("title")?g("name",d.name||e):g("title",d.title||e);for(let m of s){if(u.has(m))continue;let b=a.get(m),x=d[m]?.trim();if(x)g(m,x);else if(m==="at"||b?.kind==="date"||b?.kind==="datetime"){let D=(r.event.at??"").trim(),k=b?.kind==="date"?D?D.slice(0,10):new Date().toISOString().slice(0,10):D||new Date().toISOString();g(m,k)}else b?.kind==="enum"&&b.values&&b.values.length>0?g(m,b.values[0]):b?.kind==="bool"?g(m,"false"):(b?.kind==="int"||b?.kind==="float")&&g(m,"0")}for(let[m,b]of Object.entries(d))!u.has(m)&&b.trim()&&g(m,b);l.push("---");let p=["",`# ${e}`,""],v=(r.summary??"").trim()||Ge(r.event,500);if(v&&p.push(v,""),r.linkedDocPageId){let m=B(r.linkedDocPageId),b=r.linkedDocPageId.split("/")[2]||"document";m&&p.push(`Source document: [[${b}::${m}]]`,"")}return p.push(`Created from inbox event \`${r.event.event_id}\`.`,""),{pageId:n,content:l.join(`
`)+p.join(`
`)}}var Xa=2500,as=9e4,Ja=6,Za=2;function Jt(i){return i==="escurel"||i.startsWith("escurel:")||i.startsWith("escurel-")}function ed(i){return!Jt(i.id)&&i.backend?.kind==="markdown"&&i.capabilities?.writable===!0}function _e(i,r,e){if(r){if(typeof r.title=="string"&&r.title.trim())return r.title.trim();if(typeof r.name=="string"&&r.name.trim())return r.name.trim()}return(e&&e.trim()||B(i)||Ce(i)||i).replace(/\.md$/i,"").replace(/[_-]+/g," ").replace(/\s+/g," ").trim().replace(/\b\w/g,n=>n.toUpperCase())}var $=class extends R{constructor(){super(...arguments);this.hideHeader=!1;this.inlinePreview=!1;this.tab="inbox";this.inbox={events:[],hasMore:!1};this.queueFilter="all";this.log={events:[],hasMore:!1};this.logLabelFilter="escurel:run";this.logLabel="";this.skills=[];this.runtimes=[];this.loading=!1;this.errorMessage="";this.statusMessage="";this.candidatesByEvent={};this.candidatesLoadingByEvent={};this.ingestDocByEvent={};this.resolvedTitlesByPage={};this.assignDrafts={};this.canDismiss=!1;this.assistExpandedByEvent={};this.assistMode="search";this.spotlightQuery="";this.spotlightSkill="";this.spotlightResults=[];this.spotlightLoading=!1;this.spotlightTouched=!1;this.harnessChoice="";this.harnessMode="plan";this.harnessTriageByEvent={};this.createSkillId="";this.createTitle="";this.createNotes="";this.createFields={};this.creating=!1;this.previewOpen=!1;this.previewLoading=!1;this.previewError="";this.captureOpen=!1;this.captureSkill="";this.capturePageId="";this.captureTitle="";this.captureBody="";this.captureMode="run";this.captureHarness="";this.capturing=!1;this.candidateReqSeq=new Map;this.spotlightReqSeq=0;this.harnessPollStartedAt=new Map;this.isConnectedLive=!1;this.onWindowKeydown=e=>{e.key==="Escape"&&this.previewOpen&&(this.previewOpen=!1)}}static{this.styles=[F,ke,I`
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

      .runner-pill {
        display: inline-flex;
        align-items: center;
        gap: 6px;
        padding: 3px 9px;
        border-radius: 999px;
        font-size: 0.82em;
        border: 1px solid var(--escurel-border);
      }

      .runner-pill.online {
        color: var(--vscode-charts-green, #0b6b63);
        background: color-mix(in srgb, currentColor 11%, transparent);
        border-color: color-mix(in srgb, currentColor 30%, transparent);
      }

      .runner-pill.offline {
        color: var(--vscode-charts-orange, var(--vscode-editorWarning-foreground, #b45309));
        background: color-mix(in srgb, currentColor 11%, transparent);
        border-color: color-mix(in srgb, currentColor 30%, transparent);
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
        color: #0b6b63;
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

      .capture-drawer {
        padding: 12px 14px;
        border-bottom: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #f8fafc);
        display: grid;
        grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
        gap: 10px;
      }

      .capture-drawer .full-row {
        grid-column: 1 / -1;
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
        outline: 2px solid color-mix(in srgb, #0b6b63 35%, transparent);
        outline-offset: 0;
        border-color: #0b6b63;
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
        color: #0b6b63;
        background: color-mix(in srgb, #0b6b63 9%, transparent);
        border-color: color-mix(in srgb, #0b6b63 26%, transparent);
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
        background: color-mix(in srgb, #0b6b63 12%, transparent);
        border-color: color-mix(in srgb, #0b6b63 35%, transparent);
        color: #084c46;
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
        background: color-mix(in srgb, #0b6b63 11%, #ffffff);
        border-color: color-mix(in srgb, #0b6b63 26%, transparent);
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
        color: #0b6b63;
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
        font-size: 0.74em;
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
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 12px;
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

      /* ── Top Candidate Card ── */
      .candidate-primary {
        border: 1px solid color-mix(in srgb, #0b6b63 32%, var(--escurel-border));
        border-radius: 12px;
        padding: 15px 16px;
        background: color-mix(in srgb, #0b6b63 5%, var(--vscode-editor-background, #ffffff));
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
        }
        .queue-pane {
          border-right: 0;
          border-bottom: 1px solid var(--escurel-border);
        }
        .detail-pane {
          padding: 14px 14px 20px;
        }
        .match-row {
          flex-wrap: wrap;
        }
        .create-grid {
          grid-template-columns: 1fr;
        }
      }
    `]}connectedCallback(){super.connectedCallback(),this.isConnectedLive=!0,window.addEventListener("keydown",this.onWindowKeydown)}disconnectedCallback(){this.isConnectedLive=!1,window.removeEventListener("keydown",this.onWindowKeydown),this.spotlightTimer&&(clearTimeout(this.spotlightTimer),this.spotlightTimer=void 0),this.harnessPollTimer&&(clearInterval(this.harnessPollTimer),this.harnessPollTimer=void 0),this.copiedTimer&&(clearTimeout(this.copiedTimer),this.copiedTimer=void 0),super.disconnectedCallback()}updated(e){e.has("transport")&&this.transport&&this.transport!==this.lastTransport&&(this.lastTransport=this.transport,queueMicrotask(()=>void this.refresh())),e.has("initialEventId")&&this.initialEventId&&this.selectEventById(this.initialEventId)}selectEventById(e){let t=e.trim();t&&(this.tab="inbox",this.initialEventId=t,this.queueFilter="all",this.visibleInboxEvents.some(n=>n.event_id===t)?this.selectEvent(t):this.selectedEventId=t)}reportError(e){this.errorMessage=e}get visibleInboxEvents(){return this.inbox.events.filter(e=>!Wr(e))}get filteredQueueEvents(){let e=this.visibleInboxEvents;return this.queueFilter==="unassigned"?e.filter(t=>!t.instance_page_id):this.queueFilter==="assigned"?e.filter(t=>!!t.instance_page_id):e}get selectedEvent(){let e=this.filteredQueueEvents;if(e.length){if(this.selectedEventId){let t=e.find(n=>n.event_id===this.selectedEventId);if(t)return t}return e[0]}}get userSkills(){return this.skills.filter(e=>!Jt(e.id))}get writableSkills(){return this.skills.filter(ed)}async refresh(){if(this.transport){this.loading=!0,this.errorMessage="",this.candidatesByEvent={},this.ingestDocByEvent={};try{let[e,t,n]=await Promise.all([this.transport.listRuntimes?this.transport.listRuntimes().catch(()=>({runtimes:[]})):Promise.resolve({runtimes:[]}),this.transport.listSkills?this.transport.listSkills().catch(()=>[]):Promise.resolve([]),this.transport.listTools?this.transport.listTools().catch(()=>[]):Promise.resolve([]),this.loadInbox(!1),this.tab==="log"?this.loadEventLog(!1):Promise.resolve()]);this.runtimes=e.runtimes??[],this.skills=t??[],this.canDismiss=n.includes("dismiss_event"),this.syncSelection(),this.syncHarnessStatesFromInbox();let s=this.selectedEvent;s&&(this.syncCreateFormForEvent(s),s.instance_page_id?this.ensureTitleForPage(s.instance_page_id):this.ensureCandidates(s)),this.prefetchCandidates()}catch(e){this.errorMessage=e instanceof Error?e.message:String(e)}finally{this.loading=!1}}}syncSelection(){let e=this.visibleInboxEvents;if(this.initialEventId&&e.some(n=>n.event_id===this.initialEventId)){this.selectedEventId=this.initialEventId;return}if(this.selectedEventId&&e.some(n=>n.event_id===this.selectedEventId))return;let t=e.find(n=>!n.instance_page_id);this.selectedEventId=t?.event_id??e[0]?.event_id}syncHarnessStatesFromInbox(){let e=!1,t={...this.harnessTriageByEvent};for(let n of this.inbox.events){let s=Wr(n);if(s){if(!t[s]){let a=n.provenance?.manual;t[s]={helperEventId:n.event_id,...n.run_id?{runId:n.run_id}:{},mode:a?.mode==="run"?"run":"plan",...a?.harness?{harness:a.harness}:{},status:n.status==="processed"?"completed":"queued",steps:[],suggestedCandidates:[]}}(t[s].status==="queued"||t[s].status==="running")&&(e=!0,this.harnessPollStartedAt.has(s)||this.harnessPollStartedAt.set(s,Date.now()))}}this.harnessTriageByEvent=t,e&&this.startHarnessPolling()}async loadRows(e,t,n){let s=await n(t?e.cursor:void 0),a=new Map((t?e.events:[]).map(l=>[l.event_id,l])),d=l=>(l.events??[]).forEach(u=>a.set(u.event_id,u));for(d(s);!t&&a.size<e.events.length&&s.has_more&&s.next_cursor;)s=await n(s.next_cursor),d(s);return{events:[...a.values()],...s.next_cursor?{cursor:s.next_cursor}:{},hasMore:!!(s.has_more&&s.next_cursor)}}emitCountsChanged(){this.dispatchEvent(new CustomEvent("escurel-counts-changed",{detail:{inbox:this.visibleInboxEvents.length},bubbles:!0,composed:!0}))}async loadInbox(e){if(!this.transport?.listInbox)return;let t=e?this.diagnostics:void 0;this.inbox=await this.loadRows(this.inbox,e,async n=>{let s=await this.transport.listInbox({include_diagnostics:!0,limit:50,...n?{cursor:n}:{}});return s.diagnostics&&(t={...s.diagnostics,events:{...t?.events,...s.diagnostics.events}}),s}),this.diagnostics=t,this.emitCountsChanged()}async loadEventLog(e){if(!this.transport?.listEvents)return;let t=this.logLabelFilter.trim()||"escurel:run",n=t===this.logLabel?this.log:{events:[],hasMore:!1},s=await this.loadRows(n,e,a=>this.transport.listEvents({label_skill:t,newest_first:!0,include_system:!0,limit:50,...a?{cursor:a}:{}}));this.logLabel=t,this.log=s}async ensureTitleForPage(e){if(!(!e||this.resolvedTitlesByPage[e]||!this.transport?.expand))try{let t=await this.transport.expand(e),n=_e(e,t.frontmatter,t.page?.slug);this.resolvedTitlesByPage={...this.resolvedTitlesByPage,[e]:{title:n,skill:t.page?.skill??e.split("/")[2]??""}}}catch{}}async findCandidatesForEvent(e){let t=this.transport;if(!t)return[];let n=[],s=Vr(`${e.title??""}
${e.body??""}`).slice(0,4);if(s.length&&t.resolve){let v=await Promise.all(s.map(async m=>{try{let b=await t.resolve(`[[${m}]]`);return!b.exists||!b.page?.page_id?null:{pageId:b.page.page_id,title:_e(b.page.page_id,void 0,b.page.slug),skill:b.page.skill}}catch{return null}}));for(let m of v)m&&n.push(m)}let a,d=ts(e);if(d){let v,m=e.label_skill||"document";if(t.expand)try{let b=await t.expand(d);v=_e(d,b.frontmatter,b.page?.slug),m=b.page?.skill??m}catch{}v&&(a={pageId:d,title:v,skill:m},this.ingestDocByEvent={...this.ingestDocByEvent,[e.event_id]:a},this.resolvedTitlesByPage={...this.resolvedTitlesByPage,[d]:{title:v,skill:m}})}let l=[],u=es(e);if(u&&t.search)try{l=(await t.search(u,{k:8,page_kind:"instance"}))?.hits??[]}catch{l=[]}let g=rs(e,l,{wikilinkPages:n,...a?{ingestDoc:a}:{}}),p={};for(let v of g)this.resolvedTitlesByPage[v.pageId]||(p[v.pageId]={title:v.title,skill:v.skill});return Object.keys(p).length&&(this.resolvedTitlesByPage={...this.resolvedTitlesByPage,...p}),g}async ensureCandidates(e){if(!this.transport||e.instance_page_id||this.candidatesByEvent[e.event_id]!==void 0||this.candidatesLoadingByEvent[e.event_id])return;let t=(this.candidateReqSeq.get(e.event_id)??0)+1;this.candidateReqSeq.set(e.event_id,t),this.candidatesLoadingByEvent={...this.candidatesLoadingByEvent,[e.event_id]:!0};try{let n=await this.findCandidatesForEvent(e);if(this.candidateReqSeq.get(e.event_id)!==t)return;this.candidatesByEvent={...this.candidatesByEvent,[e.event_id]:n}}finally{this.candidateReqSeq.get(e.event_id)===t&&(this.candidatesLoadingByEvent={...this.candidatesLoadingByEvent,[e.event_id]:!1})}}async prefetchCandidates(){let e=this.visibleInboxEvents.filter(s=>!s.instance_page_id&&this.candidatesByEvent[s.event_id]===void 0).slice(0,Ja),t=0,n=async()=>{for(;this.isConnectedLive&&t<e.length;){let s=e[t++];await this.ensureCandidates(s)}};await Promise.all(Array.from({length:Math.min(Za,e.length)},()=>n()))}selectEvent(e){if(this.selectedEventId===e)return;this.selectedEventId=e,this.confirmDismissId=void 0,this.spotlightQuery="",this.spotlightSkill="",this.spotlightResults=[],this.spotlightTouched=!1,this.copiedForEvent=void 0;let t=this.visibleInboxEvents.find(n=>n.event_id===e);t&&(this.syncCreateFormForEvent(t),t.instance_page_id?this.ensureTitleForPage(t.instance_page_id):this.ensureCandidates(t))}onQueueKey(e){if(e.key!=="ArrowDown"&&e.key!=="ArrowUp")return;let t=this.filteredQueueEvents;if(!t.length)return;let n=Math.max(0,t.findIndex(d=>d.event_id===this.selectedEvent?.event_id)),s=e.key==="ArrowDown"?Math.min(t.length-1,n+1):Math.max(0,n-1),a=t[s];a&&(e.preventDefault(),this.selectEvent(a.event_id),this.updateComplete.then(()=>{this.renderRoot.querySelector(`.inbox-row[data-event-id="${CSS.escape(a.event_id)}"]`)?.focus()}))}syncCreateFormForEvent(e){if(this.createInitEventId===e.event_id)return;this.createInitEventId=e.event_id;let t=this.writableSkills,n=t.find(a=>a.id===e.label_skill)??t.find(a=>a.id==="note")??t[0];this.createSkillId=n?.id??"",this.createTitle=e.title?.trim()??"",this.createNotes=Ge(e,400);let s={};for(let a of n?.fields??[])a.required&&a.kind==="enum"&&a.values?.length&&(s[a.name]=a.values[0]);this.createFields=s}onCreateSkillChange(e){this.createSkillId=e;let t=this.writableSkills.find(s=>s.id===e),n={};for(let s of t?.fields??[])s.required&&s.kind==="enum"&&s.values?.length&&(n[s.name]=this.createFields[s.name]||s.values[0]);this.createFields=n}scheduleSpotlightSearch(){if(this.spotlightTimer&&clearTimeout(this.spotlightTimer),this.spotlightTouched=!0,!this.spotlightQuery.trim()&&!this.spotlightSkill){this.spotlightResults=[],this.spotlightLoading=!1;return}this.spotlightTimer=setTimeout(()=>{this.runSpotlightSearch()},200)}async runSpotlightSearch(){if(!this.transport)return;let e=++this.spotlightReqSeq,t=this.spotlightQuery.trim(),n=this.spotlightSkill;this.spotlightLoading=!0;try{let s=[];if(t&&this.transport.search?s=((await this.transport.search(t,{k:10,page_kind:"instance",...n?{skill:n}:{}}))?.hits??[]).filter(d=>d.page_kind!=="skill"&&!Jt(d.skill)).reduce((d,l)=>(d.some(u=>u.pageId===l.page_id)||d.push({pageId:l.page_id,title:_e(l.page_id,l.frontmatter_excerpt,l.slug),skill:l.skill,snippet:(l.snippet??"").replace(/\s+/g," ").trim()}),d),[]):n&&this.transport.listInstances&&(s=((await this.transport.listInstances(n))?.instances??[]).slice(0,20).map(d=>({pageId:d.page_id,title:_e(d.page_id,d.frontmatter),skill:d.skill||n,snippet:typeof d.frontmatter?.summary=="string"?d.frontmatter.summary.trim():""}))),e!==this.spotlightReqSeq)return;this.spotlightResults=s}catch{if(e!==this.spotlightReqSeq)return;this.spotlightResults=[]}finally{e===this.spotlightReqSeq&&(this.spotlightLoading=!1)}}async guard(e){this.errorMessage="";try{await e()}catch(t){this.errorMessage=K(t)}}async switchTab(e){this.tab=e,e==="log"&&await this.guard(()=>this.loadEventLog(!1))}onTabKey(e){let t=this.tab==="inbox"?"log":"inbox",n={ArrowRight:t,ArrowLeft:t,Home:"inbox",End:"log"}[e.key];n&&(e.preventDefault(),this.switchTab(n),this.updateComplete.then(()=>this.renderRoot.querySelector(`#tab-${n}`)?.focus()))}async assignTarget(e,t,n){let s=t.trim();if(!s){this.errorMessage="Choose a record before assigning.";return}if(!this.transport?.assignEvent){this.errorMessage="This transport does not support assign_event.";return}this.assigningId=e,this.errorMessage="";try{await this.transport.assignEvent(e,s);let a=this.harnessTriageByEvent[e];a?.helperEventId&&this.transport.assignEvent(a.helperEventId,s).catch(()=>{}),this.lastCaptured=void 0;let d=n||this.resolveTargetLabel(s);this.statusMessage=`Assigned to ${d}.`,this.statusOpenPageId=s,this.assignDrafts={...this.assignDrafts,[e]:""},await this.loadInbox(!1);let l=this.visibleInboxEvents.find(u=>!u.instance_page_id&&u.event_id!==e);this.selectedEventId=l?.event_id??this.visibleInboxEvents[0]?.event_id,l&&(this.syncCreateFormForEvent(l),this.ensureCandidates(l))}catch(a){this.errorMessage=a instanceof Error?a.message:String(a)}finally{this.assigningId=void 0}}async dismissInboxEvent(e){if(!this.transport?.dismissEvent){this.errorMessage="This transport does not support dismiss_event.";return}this.dismissingId=e.event_id,this.errorMessage="";try{await this.transport.dismissEvent(e.event_id);let t=this.harnessTriageByEvent[e.event_id];t?.helperEventId&&this.transport.dismissEvent(t.helperEventId).catch(()=>{}),this.confirmDismissId=void 0,this.statusMessage=`Dismissed "${e.title||e.event_id}".`,this.statusOpenPageId=void 0,this.lastCaptured=void 0,await this.loadInbox(!1);let n=this.visibleInboxEvents.find(s=>!s.instance_page_id&&s.event_id!==e.event_id);this.selectedEventId=n?.event_id??this.visibleInboxEvents[0]?.event_id,n&&(this.syncCreateFormForEvent(n),this.ensureCandidates(n))}catch(t){this.errorMessage=t instanceof Error?t.message:String(t),this.confirmDismissId=void 0}finally{this.dismissingId=void 0}}async createAndAssign(e){if(!this.transport?.updatePage||!this.transport?.assignEvent){this.errorMessage="This transport does not support creating and assigning records.";return}let t=this.writableSkills.find(s=>s.id===this.createSkillId);if(!t){this.errorMessage="Choose a writable skill first.";return}let n=this.createTitle.trim();if(!n){this.errorMessage="Enter a title for the new record.";return}this.creating=!0,this.errorMessage="";try{let s=this.ingestDocByEvent[e.event_id]?.pageId,a=os(t,{title:n,summary:this.createNotes,fieldValues:this.createFields,event:e,...s?{linkedDocPageId:s}:{}});await this.transport.updatePage(a.pageId,a.content,""),this.resolvedTitlesByPage={...this.resolvedTitlesByPage,[a.pageId]:{title:n,skill:t.id}},this.candidatesByEvent={},await this.assignTarget(e.event_id,a.pageId,n)}catch(s){this.errorMessage=s instanceof Error?s.message:String(s)}finally{this.creating=!1}}async askHarnessToTriage(e){if(!this.transport?.captureEvent){this.errorMessage="This transport does not support capture_event.";return}let t=this.skills.find(n=>n.id===e.label_skill&&!Jt(n.id))?.id||this.userSkills[0]?.id||e.label_skill;if(!t){this.errorMessage="No skill available to run a triage harness.";return}this.harnessStartingFor=e.event_id,this.errorMessage="";try{let n=this.ingestDocByEvent[e.event_id]?.pageId,s=ns(e,{skillId:t,mode:this.harnessMode,...this.harnessChoice?{harness:this.harnessChoice}:{},...n?{linkedDocPageId:n}:{}}),a=await this.transport.captureEvent(s),d={helperEventId:a.event_id,...a.run_id?{runId:a.run_id}:{},mode:this.harnessMode,...this.harnessChoice?{harness:this.harnessChoice}:{},status:"queued",steps:[],suggestedCandidates:[]};this.harnessTriageByEvent={...this.harnessTriageByEvent,[e.event_id]:d},this.harnessPollStartedAt.set(e.event_id,Date.now()),this.startHarnessPolling(),this.pollHarnessStates()}catch(n){this.errorMessage=n instanceof Error?n.message:String(n)}finally{this.harnessStartingFor=void 0}}startHarnessPolling(){this.harnessPollTimer||!this.isConnectedLive||(this.harnessPollTimer=setInterval(()=>{this.pollHarnessStates()},Xa))}async pollHarnessStates(){if(!this.transport?.listEvents||!this.isConnectedLive)return;let e=Object.entries(this.harnessTriageByEvent).filter(([,d])=>d.status==="queued"||d.status==="running");if(!e.length){this.harnessPollTimer&&(clearInterval(this.harnessPollTimer),this.harnessPollTimer=void 0);return}let t=Date.now(),n={...this.harnessTriageByEvent},s=!1;for(let[d,l]of e){let u=this.harnessPollStartedAt.get(d)??t;if(!(t-u>as))try{let g=await this.transport.listEvents({root_event_id:l.helperEventId,include_system:!0,limit:50}),p=is(l.helperEventId,g.events??[],{mode:l.mode,...l.harness?{harness:l.harness}:{},...l.runId?{runId:l.runId}:{}});for(let v of p.suggestedCandidates)if(!v.pageId&&v.wikilink&&this.transport.resolve)try{let m=await this.transport.resolve(`[[${v.wikilink}]]`);m.exists&&m.page?.page_id&&(v.pageId=m.page.page_id,this.resolvedTitlesByPage={...this.resolvedTitlesByPage,[m.page.page_id]:{title:_e(m.page.page_id,void 0,m.page.slug),skill:m.page.skill}})}catch{}n[d]=p,s=!0}catch{}}s&&(this.harnessTriageByEvent=n),!Object.values(n).some(d=>(d.status==="queued"||d.status==="running")&&t-(this.harnessPollStartedAt.get(d.helperEventId)??t)<=as)&&this.harnessPollTimer&&(clearInterval(this.harnessPollTimer),this.harnessPollTimer=void 0)}async copyTriagePrompt(e){let t=this.ingestDocByEvent[e.event_id]?.pageId,n=ss(e,t);try{await navigator.clipboard.writeText(n)}catch{}this.copiedForEvent=e.event_id,this.copiedTimer&&clearTimeout(this.copiedTimer),this.copiedTimer=setTimeout(()=>{this.copiedForEvent===e.event_id&&(this.copiedForEvent=void 0)},2500)}async submitCapture(){if(!this.transport?.captureEvent){this.errorMessage="This transport does not support capture_event.";return}let e=this.captureSkill.trim();if(!e){this.errorMessage="A label_skill is required to capture an event.";return}this.capturing=!0,this.errorMessage="";try{let t=yt({skill:e,...this.capturePageId.trim()?{pageId:this.capturePageId.trim()}:{},mode:this.captureMode,...this.captureHarness.trim()?{harness:this.captureHarness.trim()}:{},...this.captureTitle.trim()?{title:this.captureTitle.trim()}:{},...this.captureBody.trim()?{body:this.captureBody.trim()}:{}}),n=await this.transport.captureEvent(t);this.lastCaptured={eventId:n.event_id,...n.run_id?{runId:n.run_id}:{}},this.statusMessage=`Captured event ${n.event_id}.`,this.statusOpenPageId=void 0,this.captureTitle="",this.captureBody="",await this.loadInbox(!1)}catch(t){this.errorMessage=t instanceof Error?t.message:String(t)}finally{this.capturing=!1}}emitOpenPage(e){if(this.inlinePreview&&this.transport?.expand){this.openInlinePreview(e);return}this.dispatchEvent(new CustomEvent("escurel-open-page",{detail:{pageId:e},bubbles:!0,composed:!0}))}async openInlinePreview(e){if(this.transport?.expand){this.previewOpen=!0,this.previewLoading=!0,this.previewError="",this.previewPage={pageId:e,title:this.resolveTargetLabel(e),skill:e.split("/")[2]||"record",body:""};try{let t=await this.transport.expand(e),n=t.frontmatter??{},s=_e(e,n,t.page?.slug),a=t.page?.skill??(e.split("/")[2]||"record"),d=typeof n.summary=="string"&&n.summary.trim()?n.summary.trim():void 0,l=(t.body??"").replace(/^---\r?\n[\s\S]*?\r?\n---\r?\n?/,"").trim();this.previewPage={pageId:e,title:s,skill:a,...d?{summary:d}:{},body:l}}catch(t){this.previewError=t instanceof Error?t.message:String(t)}finally{this.previewLoading=!1}}}renderInlinePreview(){if(!this.previewOpen)return c;let e=this.previewPage,t=this.selectedEvent,n=!!(t&&!t.instance_page_id&&e?.pageId&&!this.previewLoading&&!this.previewError);return o`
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
    `}emitOpenRun(e){this.dispatchEvent(new CustomEvent("escurel-open-run",{detail:e,bubbles:!0,composed:!0}))}emitStartRunner(){this.dispatchEvent(new CustomEvent("escurel-start-runner",{bubbles:!0,composed:!0}))}diagTone(e){return e==="eligible"||e==="ready"||e==="processed"?"ok":e==="claimed"?"accent":e==="incomplete"||e==="unavailable"||e==="awaiting_assignment"||e==="queued"?"warn":e==="requirements_unmet"||e==="rejected"||e==="error"||e==="dead_letter"?"bad":"accent"}humanizeSkillLabel(e){return e.replace(/[_-]+/g," ").replace(/\b\w/g,t=>t.toUpperCase())}humanizeStatus(e,t,n){let s=t?.state??"";return e.status==="processed"||s==="processed"?{label:"Processed",tone:"ok"}:s==="claimed"?{label:"Agent working",tone:"accent",hint:"Agent working on this now\u2026"}:s==="dead_letter"||s==="error"||s==="rejected"?{label:"Failed",tone:"bad",...t?.reason?{hint:t.reason}:{}}:!e.instance_page_id&&!e.run_id?n?.hasSuggestedCandidate?{label:"Match suggested",tone:"teal"}:{label:"Needs assignment",tone:"warn"}:s==="eligible"||s==="ready"?{label:"Ready",tone:"ok"}:s==="incomplete"?{label:"Incomplete",tone:"warn",hint:"Waiting for an eligible runner."}:s==="requirements_unmet"||s==="unavailable"?{label:"Paused",tone:"warn",hint:"Paused \u2014 start the local runner to process this item."}:{label:e.status==="inbox"?"Waiting":e.status,tone:this.diagTone(s||e.status)}}resolveTargetLabel(e){let t=this.resolvedTitlesByPage[e];return t?t.title:_e(e)}renderCaptureDrawer(){if(!this.captureOpen)return c;let e=se(this.runtimes);return o`
      <section class="capture-drawer" aria-label="Capture event or quick trigger">
        <div class="field">
          <label for="capture-skill">Skill (label_skill)</label>
          <input
            id="capture-skill"
            name="capture-skill"
            type="text"
            placeholder="vendor"
            .value=${this.captureSkill}
            @input=${t=>{this.captureSkill=t.target.value}}
          />
        </div>
        <div class="field">
          <label for="capture-page">Target page (optional)</label>
          <input
            id="capture-page"
            name="capture-page"
            type="text"
            placeholder="instances/vendor/nordic-freight"
            .value=${this.capturePageId}
            @input=${t=>{this.capturePageId=t.target.value}}
          />
        </div>
        <div class="field">
          <label for="capture-mode">Mode</label>
          <select
            id="capture-mode"
            name="capture-mode"
            .value=${this.captureMode}
            @change=${t=>{this.captureMode=t.target.value}}
          >
            <option value="run">Run now</option>
            <option value="plan">Plan first</option>
          </select>
        </div>
        <div class="field">
          <label for="capture-harness">Harness</label>
          <select
            id="capture-harness"
            name="capture-harness"
            .value=${this.captureHarness}
            @change=${t=>{this.captureHarness=t.target.value}}
          >
            <option value="">Auto</option>
            ${e.harnesses.map(t=>o`<option value=${t.name}>${t.name}</option>`)}
          </select>
        </div>
        <div class="field full-row">
          <label for="capture-title">Title (optional)</label>
          <input
            id="capture-title"
            name="capture-title"
            type="text"
            placeholder="Manual SLA check"
            .value=${this.captureTitle}
            @input=${t=>{this.captureTitle=t.target.value}}
          />
        </div>
        <div class="field full-row">
          <label for="capture-body">Body (optional)</label>
          <textarea
            id="capture-body"
            name="capture-body"
            placeholder="Started from the workbench."
            .value=${this.captureBody}
            @input=${t=>{this.captureBody=t.target.value}}
          ></textarea>
        </div>
        <div class="drawer-actions full-row">
          <button
            type="button"
            class="primary"
            data-action="submit-capture"
            ?disabled=${this.capturing}
            @click=${()=>void this.submitCapture()}
          >
            ${this.capturing?o`<span class="escurel-spinner" aria-hidden="true"></span>Capturing…`:"Capture & Trigger"}
          </button>
          <button
            type="button"
            @click=${()=>{this.captureOpen=!1}}
          >
            Cancel
          </button>
        </div>
      </section>
    `}renderHarnessCard(e){let t=this.harnessTriageByEvent[e.event_id];if(!t)return c;let n=t.status==="queued"||t.status==="running";return o`
      <section class="harness-card" data-harness-triage=${e.event_id}>
        <div class="candidate-head">
          <span class="section-label">
            ${n?"Harness triaging\u2026":t.status==="failed"?"Harness triage failed":"Harness recommendation"}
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
        ${t.summary?o`<p class="event-body">${t.summary}</p>`:c}
        ${t.steps.length?o`<ul class="harness-steps">
              ${t.steps.map(s=>o`<li>${s}</li>`)}
            </ul>`:n?o`<p class="helper-note">Searching your knowledge base and preparing suggestions…</p>`:c}
        ${t.suggestedCandidates.some(s=>s.pageId)?o`<div class="other-matches">
              ${t.suggestedCandidates.filter(s=>!!s.pageId).map(s=>o`
                    <div class="match-row">
                      <div class="match-row-main">
                        <div class="match-row-title">
                          <span class="match-row-name">${this.resolveTargetLabel(s.pageId)}</span>
                          <span class="skill-pill">${this.humanizeSkillLabel(s.pageId.split("/")[2]||"record")}</span>
                        </div>
                        ${s.rationale?o`<span class="match-row-snippet">${s.rationale}</span>`:c}
                      </div>
                      <div class="match-row-actions">
                        <button
                          type="button"
                          class="ghost"
                          @click=${()=>this.emitOpenPage(s.pageId)}
                        >
                          Preview
                        </button>
                        <button
                          type="button"
                          class="primary"
                          data-assign-harness-btn=${s.pageId}
                          ?disabled=${this.assigningId===e.event_id}
                          @click=${()=>void this.assignTarget(e.event_id,s.pageId)}
                        >
                          Assign
                        </button>
                      </div>
                    </div>
                  `)}
            </div>`:c}
      </section>
    `}renderAssignmentAssistant(e,t){let n=se(this.runtimes),s=n.onlineCount>0,a=this.assistExpandedByEvent[e.event_id]??!t,d=this.spotlightQuery.trim(),l=d.startsWith("markdown/")||d.startsWith("instances/");if(!a)return o`
        <button
          type="button"
          class="assist-toggle"
          data-action="toggle-assist"
          @click=${()=>{this.assistExpandedByEvent={...this.assistExpandedByEvent,[e.event_id]:!0}}}
        >
          Find another record, ask a harness, or create new
        </button>
      `;let g=(this.writableSkills.find(p=>p.id===this.createSkillId)?.fields??[]).filter(p=>p.required&&p.name!=="title"&&p.name!=="name"&&p.name!=="at");return o`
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
              <strong>No strong match found yet</strong> — search your knowledge base, ask an agent harness, or create a new record.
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
            Ask Harness
          </button>
          <button
            type="button"
            class="seg-btn"
            data-assist-mode="create"
            aria-pressed=${this.assistMode==="create"?"true":"false"}
            @click=${()=>{this.assistMode="create",this.syncCreateFormForEvent(e)}}
          >
            Create New
          </button>
        </div>

        ${this.assistMode==="search"?o`
              <input
                type="text"
                class="spotlight-input"
                data-spotlight-search=${e.event_id}
                placeholder="Search records semantically or by keyword…"
                .value=${this.spotlightQuery}
                @input=${p=>{this.spotlightQuery=p.target.value,this.scheduleSpotlightSearch()}}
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
                    ${this.userSkills.slice(0,8).map(p=>o`
                        <button
                          type="button"
                          class="filter-chip"
                          data-skill-filter=${p.id}
                          aria-pressed=${this.spotlightSkill===p.id?"true":"false"}
                          @click=${()=>{this.spotlightSkill=p.id,this.spotlightTouched=!0,this.runSpotlightSearch()}}
                        >
                          ${p.title||this.humanizeSkillLabel(p.id)}
                        </button>
                      `)}
                  </div>`:c}
              ${this.spotlightLoading?o`<div class="loading-card">Searching records…</div>`:this.spotlightResults.length||l?o`<div class="other-matches">
                      ${l?o`
                            <div class="match-row">
                              <div class="match-row-main">
                                <div class="match-row-title">
                                  <span class="match-row-name">${d}</span>
                                  <span class="skill-pill">Direct path</span>
                                </div>
                              </div>
                              <div class="match-row-actions">
                                <button
                                  type="button"
                                  class="primary"
                                  data-assign-direct-btn=${e.event_id}
                                  ?disabled=${this.assigningId===e.event_id}
                                  @click=${()=>void this.assignTarget(e.event_id,d)}
                                >
                                  Assign
                                </button>
                              </div>
                            </div>
                          `:c}
                      ${this.spotlightResults.map(p=>o`
                          <div class="match-row" data-search-hit=${p.pageId}>
                            <div class="match-row-main">
                              <div class="match-row-title">
                                <span class="match-row-name" title=${p.title}>${p.title}</span>
                                <span class="skill-pill">${this.humanizeSkillLabel(p.skill)}</span>
                              </div>
                              ${p.snippet?o`<span class="match-row-snippet">${p.snippet}</span>`:c}
                            </div>
                            <div class="match-row-actions">
                              <button
                                type="button"
                                class="ghost"
                                @click=${()=>this.emitOpenPage(p.pageId)}
                              >
                                Preview
                              </button>
                              <button
                                type="button"
                                data-assign-search-btn=${p.pageId}
                                ?disabled=${this.assigningId===e.event_id}
                                @click=${()=>void this.assignTarget(e.event_id,p.pageId,p.title)}
                              >
                                Assign
                              </button>
                            </div>
                          </div>
                        `)}
                    </div>`:this.spotlightTouched?o`<p class="helper-note">No matching records found. Try another term, pick a skill above, or switch to Create New.</p>`:o`<p class="helper-note">Type a topic or click a skill pill to browse existing records.</p>`}
            `:c}

        ${this.assistMode==="harness"?s?o`
                <p class="helper-note">
                  Ask a local runner harness to search your knowledge base and recommend or assign the best record.
                </p>
                <div class="field">
                  <label>Harness</label>
                  <div class="pill-row">
                    <button
                      type="button"
                      class="filter-chip"
                      aria-pressed=${this.harnessChoice===""?"true":"false"}
                      @click=${()=>{this.harnessChoice=""}}
                    >
                      Auto
                    </button>
                    ${n.harnesses.map(p=>o`
                        <button
                          type="button"
                          class="filter-chip"
                          aria-pressed=${this.harnessChoice===p.name?"true":"false"}
                          @click=${()=>{this.harnessChoice=p.name}}
                        >
                          ${p.name}
                        </button>
                      `)}
                  </div>
                </div>
                <div class="field">
                  <label>Mode</label>
                  <div class="pill-row">
                    <button
                      type="button"
                      class="filter-chip"
                      aria-pressed=${this.harnessMode==="plan"?"true":"false"}
                      @click=${()=>{this.harnessMode="plan"}}
                    >
                      Suggest first (Plan)
                    </button>
                    <button
                      type="button"
                      class="filter-chip"
                      aria-pressed=${this.harnessMode==="run"?"true":"false"}
                      @click=${()=>{this.harnessMode="run"}}
                    >
                      Auto-assign (Run)
                    </button>
                  </div>
                </div>
                <div class="drawer-actions">
                  <button
                    type="button"
                    class="primary"
                    data-ask-harness-btn=${e.event_id}
                    ?disabled=${this.harnessStartingFor===e.event_id}
                    @click=${()=>void this.askHarnessToTriage(e)}
                  >
                    ${this.harnessStartingFor===e.event_id?o`<span class="escurel-spinner" aria-hidden="true"></span>Starting harness…`:"Ask Harness to Triage"}
                  </button>
                  <button
                    type="button"
                    data-copy-prompt-btn=${e.event_id}
                    @click=${()=>void this.copyTriagePrompt(e)}
                  >
                    ${this.copiedForEvent===e.event_id?"Copied":"Copy Triage Prompt"}
                  </button>
                </div>
              `:o`
                <p class="helper-note">
                  Local runner is offline — start it to run an agent harness right here, or copy a ready-made prompt for Claude / Codex.
                </p>
                <div class="drawer-actions">
                  <button
                    type="button"
                    class="primary"
                    data-action="start-runner"
                    @click=${()=>this.emitStartRunner()}
                  >
                    Start Local Runner
                  </button>
                  <button
                    type="button"
                    data-copy-prompt-btn=${e.event_id}
                    @click=${()=>void this.copyTriagePrompt(e)}
                  >
                    ${this.copiedForEvent===e.event_id?"Copied":"Copy Triage Prompt"}
                  </button>
                </div>
              `:c}

        ${this.assistMode==="create"?this.writableSkills.length?o`
                <div class="create-grid">
                  <div class="field">
                    <label for="create-skill">Skill</label>
                    <select
                      id="create-skill"
                      .value=${this.createSkillId}
                      @change=${p=>{this.onCreateSkillChange(p.target.value)}}
                    >
                      ${this.writableSkills.map(p=>o`<option value=${p.id}>${p.title||this.humanizeSkillLabel(p.id)}</option>`)}
                    </select>
                  </div>
                  <div class="field">
                    <label for="create-title">Title</label>
                    <input
                      id="create-title"
                      type="text"
                      data-create-title=${e.event_id}
                      .value=${this.createTitle}
                      @input=${p=>{this.createTitle=p.target.value}}
                    />
                  </div>
                  ${g.map(p=>p.kind==="enum"&&p.values?.length?o`
                          <div class="field">
                            <label for=${`create-field-${p.name}`}>${p.label||this.humanizeSkillLabel(p.name)}</label>
                            <select
                              id=${`create-field-${p.name}`}
                              .value=${this.createFields[p.name]??p.values[0]}
                              @change=${v=>{this.createFields={...this.createFields,[p.name]:v.target.value}}}
                            >
                              ${p.values.map(v=>o`<option value=${v}>${v}</option>`)}
                            </select>
                          </div>
                        `:o`
                          <div class="field">
                            <label for=${`create-field-${p.name}`}>${p.label||this.humanizeSkillLabel(p.name)}</label>
                            <input
                              id=${`create-field-${p.name}`}
                              type="text"
                              .value=${this.createFields[p.name]??""}
                              @input=${v=>{this.createFields={...this.createFields,[p.name]:v.target.value}}}
                            />
                          </div>
                        `)}
                  <div class="field full-row">
                    <label for="create-notes">Notes (optional)</label>
                    <textarea
                      id="create-notes"
                      .value=${this.createNotes}
                      @input=${p=>{this.createNotes=p.target.value}}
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
    `}renderDetailPane(e){let t=this.diagnostics?.events?.[e.event_id],n=this.candidatesByEvent[e.event_id],s=!!this.candidatesLoadingByEvent[e.event_id],a=!!(!e.instance_page_id&&n?.some(v=>v.confidence==="high"||v.confidence==="medium")),d=this.humanizeStatus(e,t,{hasSuggestedCandidate:a}),l=Or(e)||Ge(e,420),u=this.ingestDocByEvent[e.event_id],g=n?.[0],p=n?.slice(1)??[];return o`
      <div class="detail-inner" data-detail-event-id=${e.event_id}>
        <div class="detail-header">
          <div class="detail-title-row">
            <h2 class="detail-title">${e.title||e.event_id}</h2>
            <div class="detail-header-actions">
              <span class=${`badge ${d.tone}`} data-diag-state=${t?.state??""}>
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
          ${this.confirmDismissId===e.event_id?ae({message:`Dismiss "${e.title||e.event_id}" from Inbox?`,button:"Dismiss",detail:"Removes this item from your Inbox without assigning it to a record."},()=>void this.dismissInboxEvent(e),()=>{this.confirmDismissId=void 0},{busy:this.dismissingId===e.event_id,busyLabel:"Dismissing\u2026"}):c}
          <div class="event-meta">
            <span>${this.humanizeSkillLabel(e.label_skill)}</span>
            ${e.source?o`<span>· ${this.humanizeSkillLabel(e.source)}</span>`:c}
            ${e.at?o`<span title=${X(e.at)}>· ${Me(e.at)}</span>`:c}
          </div>
        </div>

        ${l||u&&g?.pageId!==u.pageId?o`
              <div class="preview-block">
                ${l?o`<p class="event-body">${l}</p>`:c}
                ${u&&g?.pageId!==u.pageId?o`<div class="linked-doc-row">
                      <span>Uploaded file: <strong>${u.title}</strong></span>
                      <button
                        type="button"
                        class="link"
                        @click=${()=>this.emitOpenPage(u.pageId)}
                      >
                        Open
                      </button>
                    </div>`:c}
              </div>
            `:c}

        ${d.hint?o`<div class="diag-line">${d.hint}</div>`:c}

        ${e.instance_page_id?o`
              <section class="assigned-card">
                <div class="assigned-info">
                  <span class="section-label">Assigned record</span>
                  <span class="assigned-title">${this.resolveTargetLabel(e.instance_page_id)}</span>
                </div>
                <div class="candidate-actions">
                  <button
                    type="button"
                    class="primary"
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
                      </button>`:c}
                </div>
              </section>
            `:o`
              ${s&&!n?o`<div class="loading-card">Searching your knowledge base for matching records…</div>`:g?o`
                      <section class="candidate-primary" data-top-candidate=${g.pageId}>
                        <div class="candidate-head">
                          <span class="section-label">Suggested match</span>
                          <span class="badge teal">${g.reason}</span>
                        </div>
                        <div class="candidate-title-group">
                          <span class="candidate-title">${g.title}</span>
                          <span class="skill-pill">${this.humanizeSkillLabel(g.skill)}</span>
                        </div>
                        ${g.snippet?o`<p class="candidate-snippet">${g.snippet}</p>`:c}
                        <div class="candidate-actions">
                          <button
                            type="button"
                            class="primary"
                            data-assign-candidate-btn=${g.pageId}
                            ?disabled=${this.assigningId===e.event_id}
                            @click=${()=>void this.assignTarget(e.event_id,g.pageId,g.title)}
                          >
                            ${this.assigningId===e.event_id?o`<span class="escurel-spinner" aria-hidden="true"></span>Assigning…`:`Assign to "${g.title}"`}
                          </button>
                          <button
                            type="button"
                            @click=${()=>this.emitOpenPage(g.pageId)}
                          >
                            Preview
                          </button>
                        </div>
                      </section>
                      ${p.length?o`
                            <span class="section-label">Other close matches</span>
                            <div class="other-matches">
                              ${p.map(v=>o`
                                  <div class="match-row" data-candidate-row=${v.pageId}>
                                    <div class="match-row-main">
                                      <div class="match-row-title">
                                        <span class="match-row-name" title=${v.title}>${v.title}</span>
                                        <span class="skill-pill">${this.humanizeSkillLabel(v.skill)}</span>
                                      </div>
                                      ${v.snippet?o`<span class="match-row-snippet">${v.snippet}</span>`:o`<span class="match-row-snippet">${v.reason}</span>`}
                                    </div>
                                    <div class="match-row-actions">
                                      <button
                                        type="button"
                                        class="ghost"
                                        @click=${()=>this.emitOpenPage(v.pageId)}
                                      >
                                        Preview
                                      </button>
                                      <button
                                        type="button"
                                        data-assign-candidate-btn=${v.pageId}
                                        ?disabled=${this.assigningId===e.event_id}
                                        @click=${()=>void this.assignTarget(e.event_id,v.pageId,v.title)}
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
              ${!s||n?this.renderAssignmentAssistant(e,!!g):c}
            `}

        <details class="event-details">
          <summary>Technical details</summary>
          <div class="details-grid">
            <span>Event ID: ${e.event_id}</span>
            ${e.instance_page_id?o`<span>Target path: ${e.instance_page_id}</span>`:c}
            ${t?.reason?o`<span>Diagnostic: ${t.reason}</span>`:c}
            ${Nr(e)?o`<details class="event-raw">
                  <summary>Raw event data</summary>
                  <pre>${ct(e.body??void 0)}</pre>
                </details>`:c}
          </div>
        </details>
      </div>
    `}renderLogEventCard(e){let t=Or(e),n=this.humanizeStatus(e,void 0);return o`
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
          ${e.at?o`<span>· ${X(e.at)}</span>`:c}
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
            ${Nr(e)?o`<details class="event-raw">
                  <summary>Raw event data</summary>
                  <pre>${ct(e.body??void 0)}</pre>
                </details>`:c}
          </div>
        </details>
      </article>
    `}renderInboxView(){let e=this.visibleInboxEvents;if(!e.length)return o`
        <div class="empty-state empty-state-margin" role="status">
          ${this.loading?"Loading inbox\u2026":"Inbox is clear. Capture an event to trigger a run."}
        </div>
      `;let t=e.filter(l=>!l.instance_page_id).length,n=e.length-t,s=t>0&&n>0,a=this.filteredQueueEvents,d=this.selectedEvent;return o`
      <div class="triage-split">
        <aside class="queue-pane" aria-label="Inbox queue">
          ${s?o`
                <div class="queue-filters" role="group" aria-label="Filter inbox items">
                  <button
                    type="button"
                    class="filter-chip"
                    data-queue-filter="all"
                    aria-pressed=${this.queueFilter==="all"?"true":"false"}
                    @click=${()=>{this.queueFilter="all"}}
                  >
                    All (${e.length})
                  </button>
                  <button
                    type="button"
                    class="filter-chip"
                    data-queue-filter="unassigned"
                    aria-pressed=${this.queueFilter==="unassigned"?"true":"false"}
                    @click=${()=>{this.queueFilter="unassigned"}}
                  >
                    Needs assignment (${t})
                  </button>
                  <button
                    type="button"
                    class="filter-chip"
                    data-queue-filter="assigned"
                    aria-pressed=${this.queueFilter==="assigned"?"true":"false"}
                    @click=${()=>{this.queueFilter="assigned"}}
                  >
                    Assigned (${n})
                  </button>
                </div>
              `:c}
          <div class="queue-list" @keydown=${this.onQueueKey}>
            ${a.map(l=>{let u=this.diagnostics?.events?.[l.event_id],g=this.candidatesByEvent[l.event_id],p=!!(!l.instance_page_id&&g?.some(x=>x.confidence==="high"||x.confidence==="medium")),v=this.humanizeStatus(l,u,{hasSuggestedCandidate:p}),m=v.label==="Match suggested"?"Suggested":v.label,b=d?.event_id===l.event_id;return o`
                <button
                  type="button"
                  class="inbox-row"
                  data-event-id=${l.event_id}
                  data-diag-state=${u?.state??""}
                  aria-current=${b?"true":"false"}
                  @click=${()=>this.selectEvent(l.event_id)}
                >
                  <div class="row-top">
                    <span class="row-title" title=${l.title||l.event_id}>
                      ${l.title||l.event_id}
                    </span>
                    ${l.at?o`<span class="row-date" title=${X(l.at)}>${Me(l.at)}</span>`:c}
                  </div>
                  <div class="row-bottom">
                    <span class="row-meta">
                      ${this.humanizeSkillLabel(l.label_skill)}${l.source?` \xB7 ${this.humanizeSkillLabel(l.source)}`:""}
                    </span>
                    <span class=${`row-state ${v.tone}`}>
                      <span class="event-status-dot" aria-hidden="true"></span>${m}
                    </span>
                  </div>
                </button>
              `})}
            ${this.inbox.hasMore?o`<button
                  type="button"
                  class="queue-more"
                  @click=${()=>void this.guard(()=>this.loadInbox(!0))}
                >
                  Load more
                </button>`:c}
          </div>
        </aside>
        <section class="detail-pane" aria-label="Selected inbox item">
          ${d?this.renderDetailPane(d):o`<div class="empty-state">Select an inbox item to triage it.</div>`}
        </section>
      </div>
    `}render(){let e=se(this.runtimes),t=e.onlineCount>0,n=this.visibleInboxEvents.length,s=o`
      <span class=${`runner-pill ${t?"online":"offline"}`}>
        ${t?`${e.onlineCount} runner${e.onlineCount===1?"":"s"} online`:"No runner online"}
      </span>
      ${t?c:o`<button
            type="button"
            data-action="start-runner"
            @click=${()=>this.emitStartRunner()}
          >
            Start Local Runner
          </button>`}
      <button
        type="button"
        class="primary"
        data-action="toggle-capture"
        @click=${()=>{this.captureOpen=!this.captureOpen}}
      >
        ${this.captureOpen?"Close Drawer":"+ Run Skill"}
      </button>
      ${this.hideHeader?c:o`<button type="button" @click=${()=>void this.refresh()}>Refresh</button>`}
    `,a=!!(this.loading||this.assigningId||this.dismissingId||this.creating||this.harnessStartingFor||this.capturing),d=this.dismissingId?"Dismissing inbox item\u2026":this.assigningId?"Assigning inbox item\u2026":this.creating?"Creating record\u2026":this.harnessStartingFor?"Starting harness\u2026":this.capturing?"Capturing event\u2026":"Loading inbox\u2026";return o`
      ${a?o`<div class="escurel-progress-bar" role="progressbar" aria-label=${d}></div>`:c}
      ${this.hideHeader?c:o`<header class="panel-header">
            <span class="title">Inbox &amp; Events</span>
            ${s}
          </header>`}

      <nav class="tabs" role="tablist" aria-label="Inbox and Event Log tabs" @keydown=${this.onTabKey}>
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
          Inbox (${n})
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
          Event Log
        </button>
        ${this.hideHeader?o`<span class="tabs-spacer"></span><div class="tabs-actions">${s}</div>`:c}
      </nav>

      ${this.renderCaptureDrawer()}

      <main class=${this.tab==="log"?"body log-view":"body"}>
        ${this.errorMessage||this.statusMessage?o`<div class="banner-wrap">
              ${this.errorMessage?o`<div class="banner error" role="alert">${this.errorMessage}</div>`:c}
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
                  @input=${l=>{this.logLabelFilter=l.target.value}}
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
                    ${this.log.events.map(l=>this.renderLogEventCard(l))}
                    ${this.log.hasMore?o`<button type="button" @click=${()=>void this.guard(()=>this.loadEventLog(!0))}>
                          Load more
                        </button>`:c}
                  `:o`<div class="empty-state" role="status">
                    No events found for <code>${this.logLabelFilter||"escurel:run"}</code>.
                  </div>`}
            </div>`}
      </main>
      ${this.renderInlinePreview()}
    `}};h([y({attribute:!1})],$.prototype,"transport",2),h([y({type:Boolean})],$.prototype,"hideHeader",2),h([y({type:String})],$.prototype,"initialEventId",2),h([y({type:Boolean})],$.prototype,"inlinePreview",2),h([f()],$.prototype,"tab",2),h([f()],$.prototype,"inbox",2),h([f()],$.prototype,"diagnostics",2),h([f()],$.prototype,"queueFilter",2),h([f()],$.prototype,"selectedEventId",2),h([f()],$.prototype,"log",2),h([f()],$.prototype,"logLabelFilter",2),h([f()],$.prototype,"skills",2),h([f()],$.prototype,"runtimes",2),h([f()],$.prototype,"loading",2),h([f()],$.prototype,"errorMessage",2),h([f()],$.prototype,"statusMessage",2),h([f()],$.prototype,"statusOpenPageId",2),h([f()],$.prototype,"candidatesByEvent",2),h([f()],$.prototype,"candidatesLoadingByEvent",2),h([f()],$.prototype,"ingestDocByEvent",2),h([f()],$.prototype,"resolvedTitlesByPage",2),h([f()],$.prototype,"assignDrafts",2),h([f()],$.prototype,"assigningId",2),h([f()],$.prototype,"canDismiss",2),h([f()],$.prototype,"confirmDismissId",2),h([f()],$.prototype,"dismissingId",2),h([f()],$.prototype,"assistExpandedByEvent",2),h([f()],$.prototype,"assistMode",2),h([f()],$.prototype,"spotlightQuery",2),h([f()],$.prototype,"spotlightSkill",2),h([f()],$.prototype,"spotlightResults",2),h([f()],$.prototype,"spotlightLoading",2),h([f()],$.prototype,"spotlightTouched",2),h([f()],$.prototype,"harnessChoice",2),h([f()],$.prototype,"harnessMode",2),h([f()],$.prototype,"harnessStartingFor",2),h([f()],$.prototype,"harnessTriageByEvent",2),h([f()],$.prototype,"copiedForEvent",2),h([f()],$.prototype,"createSkillId",2),h([f()],$.prototype,"createTitle",2),h([f()],$.prototype,"createNotes",2),h([f()],$.prototype,"createFields",2),h([f()],$.prototype,"creating",2),h([f()],$.prototype,"previewOpen",2),h([f()],$.prototype,"previewLoading",2),h([f()],$.prototype,"previewError",2),h([f()],$.prototype,"previewPage",2),h([f()],$.prototype,"captureOpen",2),h([f()],$.prototype,"captureSkill",2),h([f()],$.prototype,"capturePageId",2),h([f()],$.prototype,"captureTitle",2),h([f()],$.prototype,"captureBody",2),h([f()],$.prototype,"captureMode",2),h([f()],$.prototype,"captureHarness",2),h([f()],$.prototype,"capturing",2),h([f()],$.prototype,"lastCaptured",2);customElements.get("escurel-inbox-panel")||customElements.define("escurel-inbox-panel",$);function fg(i){return new fe({workspace:i})}function mg(i,r){let e=document.createElement("escurel-knowledge-explorer");return r.initialPageId&&(e.initialPageId=r.initialPageId),e.hostCapabilities=["show-runs","open-run","open-thread"],e.transport=new fe({workspace:r.workspace}),i.replaceChildren(e),e}function vg(i,r){let e=document.createElement("escurel-inspector-shell");return r.activeTab&&(e.activeTab=r.activeTab),r.initialQueryRef&&(e.initialQueryRef=r.initialQueryRef),r.defaultToolProfile&&(e.defaultToolProfile=r.defaultToolProfile),e.transport=new fe({workspace:r.workspace}),i.replaceChildren(e),e}function bg(i,r){let e=document.createElement("escurel-runs-panel");return r.initialRunId&&(e.initialRunId=r.initialRunId),e.transport=new fe({workspace:r.workspace}),i.replaceChildren(e),e}function xg(i,r){let e=document.createElement("escurel-chat-panel");return r.channel&&(e.channel=r.channel),r.channels&&(e.channels=r.channels),e.transport=new fe({workspace:r.workspace}),i.replaceChildren(e),e}function yg(i,r){let e=document.createElement("escurel-inbox-panel");return e.transport=new fe({workspace:r.workspace}),i.replaceChildren(e),e}export{vi as AGENT_SKILL_ID,Mr as EscurelChat,be as EscurelChatPanel,Tr as EscurelDetails,$ as EscurelInboxPanel,L as EscurelInspectorShell,S as EscurelKnowledgeExplorer,Ve as EscurelOverview,le as EscurelPageAsUi,Wt as EscurelReviewPreview,ee as EscurelRunDetail,je as EscurelRunTranscript,z as EscurelRunsPanel,Ue as EscurelSkillPage,J as EscurelThreadCanvas,N as EscurelTriggerDialog,ps as KNOWLEDGE_EXTRA_TOOL_NAMES,us as KNOWLEDGE_PROFILE_TOOL_NAMES,gs as KNOWLEDGE_PROFILE_TOOL_SET,qu as MAX_ZOOM,Hu as MIN_ZOOM,wd as NIDOREL_LIGHT_CSS,Is as NIDOREL_LIGHT_TOKENS,Ur as PERSONAL_PROFILE_TOOL_NAMES,hs as PERSONAL_PROFILE_TOOL_SET,Ms as RUN_CONTROL_LABEL,Fs as RUN_CONTROL_RESULT_LABEL,fe as TauriTransport,mi as buildApprovalEvent,yi as buildListInstancesArgs,yt as buildManualTriggerEvent,Ls as buildRunControlEvent,xi as buildSearchArgs,Va as buildThreadGraph,Fn as clampZoom,jn as collectRecentRuns,fg as createTauriTransport,hr as deriveCapabilities,li as fieldRows,ut as filterToolsByProfile,Ln as fitToBounds,Qo as isDuplicateDocumentBody,xg as mountEscurelChat,mg as mountEscurelExplorer,yg as mountEscurelInbox,vg as mountEscurelInspector,bg as mountEscurelRuns,wi as normalizeNeighbours,gr as normalizeToolDescriptors,Bn as panToReveal,Mn as personIcon,$i as resolveCapabilities,kt as sendRunControlViaTransport,bt as splitButton,se as summarizeOnlineRuntimes,F as theme,ki as toServerNeighbourDirection,Pn as typeIcon,bi as unwrapMcpToolResult,Cr as zoomAboutPoint};
/*! Bundled license information:

@lit/reactive-element/css-tag.js:
  (**
   * @license
   * Copyright 2019 Google LLC
   * SPDX-License-Identifier: BSD-3-Clause
   *)

@lit/reactive-element/reactive-element.js:
  (**
   * @license
   * Copyright 2017 Google LLC
   * SPDX-License-Identifier: BSD-3-Clause
   *)

lit-html/lit-html.js:
  (**
   * @license
   * Copyright 2017 Google LLC
   * SPDX-License-Identifier: BSD-3-Clause
   *)

lit-element/lit-element.js:
  (**
   * @license
   * Copyright 2017 Google LLC
   * SPDX-License-Identifier: BSD-3-Clause
   *)

lit-html/is-server.js:
  (**
   * @license
   * Copyright 2022 Google LLC
   * SPDX-License-Identifier: BSD-3-Clause
   *)

@lit/reactive-element/decorators/custom-element.js:
  (**
   * @license
   * Copyright 2017 Google LLC
   * SPDX-License-Identifier: BSD-3-Clause
   *)

@lit/reactive-element/decorators/property.js:
  (**
   * @license
   * Copyright 2017 Google LLC
   * SPDX-License-Identifier: BSD-3-Clause
   *)

@lit/reactive-element/decorators/state.js:
  (**
   * @license
   * Copyright 2017 Google LLC
   * SPDX-License-Identifier: BSD-3-Clause
   *)

@lit/reactive-element/decorators/event-options.js:
  (**
   * @license
   * Copyright 2017 Google LLC
   * SPDX-License-Identifier: BSD-3-Clause
   *)

@lit/reactive-element/decorators/base.js:
  (**
   * @license
   * Copyright 2017 Google LLC
   * SPDX-License-Identifier: BSD-3-Clause
   *)

@lit/reactive-element/decorators/query.js:
  (**
   * @license
   * Copyright 2017 Google LLC
   * SPDX-License-Identifier: BSD-3-Clause
   *)

@lit/reactive-element/decorators/query-all.js:
  (**
   * @license
   * Copyright 2017 Google LLC
   * SPDX-License-Identifier: BSD-3-Clause
   *)

@lit/reactive-element/decorators/query-async.js:
  (**
   * @license
   * Copyright 2017 Google LLC
   * SPDX-License-Identifier: BSD-3-Clause
   *)

@lit/reactive-element/decorators/query-assigned-elements.js:
  (**
   * @license
   * Copyright 2021 Google LLC
   * SPDX-License-Identifier: BSD-3-Clause
   *)

@lit/reactive-element/decorators/query-assigned-nodes.js:
  (**
   * @license
   * Copyright 2017 Google LLC
   * SPDX-License-Identifier: BSD-3-Clause
   *)

lit-html/directive.js:
  (**
   * @license
   * Copyright 2017 Google LLC
   * SPDX-License-Identifier: BSD-3-Clause
   *)
*/
