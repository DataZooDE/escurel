var Hs=Object.defineProperty;var Vs=Object.getOwnPropertyDescriptor;var u=(n,r,e,t)=>{for(var s=t>1?void 0:t?Vs(r,e):r,i=n.length-1,a;i>=0;i--)(a=n[i])&&(s=(t?a(r,e,s):a(s))||s);return t&&s&&Hs(r,e,s),s};var Ar=["list_skills","list_instances","search","resolve","expand","neighbours","update_page","delete_page","ingest_upload","provenance_ancestry"],Ws=["fetch_blob","validate","capture_event","list_events","list_inbox","assign_event","query_instance","list_drafts","diff_draft","promote_draft","discard_draft"],qs=[...Ar,...Ws],Us=new Set(Ar),js=new Set(qs);function st(n,r){return r==="personal"?n.filter(e=>Us.has(e.name)):r==="knowledge"?n.filter(e=>js.has(e.name)):[...n]}var it=globalThis,ot=it.ShadowRoot&&(it.ShadyCSS===void 0||it.ShadyCSS.nativeShadow)&&"adoptedStyleSheets"in Document.prototype&&"replace"in CSSStyleSheet.prototype,Vt=Symbol(),Pr=new WeakMap,Ve=class{constructor(r,e,t){if(this._$cssResult$=!0,t!==Vt)throw Error("CSSResult is not constructable. Use `unsafeCSS` or `css` instead.");this.cssText=r,this.t=e}get styleSheet(){let r=this.o,e=this.t;if(ot&&r===void 0){let t=e!==void 0&&e.length===1;t&&(r=Pr.get(e)),r===void 0&&((this.o=r=new CSSStyleSheet).replaceSync(this.cssText),t&&Pr.set(e,r))}return r}toString(){return this.cssText}},Mr=n=>new Ve(typeof n=="string"?n:n+"",void 0,Vt),$=(n,...r)=>{let e=n.length===1?n[0]:r.reduce((t,s,i)=>t+(a=>{if(a._$cssResult$===!0)return a.cssText;if(typeof a=="number")return a;throw Error("Value passed to 'css' function must be a 'css' function result: "+a+". Use 'unsafeCSS' to pass non-literal values, but take care to ensure page security.")})(s)+n[i+1],n[0]);return new Ve(e,n,Vt)},Fr=(n,r)=>{if(ot)n.adoptedStyleSheets=r.map(e=>e instanceof CSSStyleSheet?e:e.styleSheet);else for(let e of r){let t=document.createElement("style"),s=it.litNonce;s!==void 0&&t.setAttribute("nonce",s),t.textContent=e.cssText,n.appendChild(t)}},Wt=ot?n=>n:n=>n instanceof CSSStyleSheet?(r=>{let e="";for(let t of r.cssRules)e+=t.cssText;return Mr(e)})(n):n;var{is:Gs,defineProperty:Ks,getOwnPropertyDescriptor:Qs,getOwnPropertyNames:Ys,getOwnPropertySymbols:Xs,getPrototypeOf:Zs}=Object,at=globalThis,Lr=at.trustedTypes,Js=Lr?Lr.emptyScript:"",ei=at.reactiveElementPolyfillSupport,We=(n,r)=>n,qe={toAttribute(n,r){switch(r){case Boolean:n=n?Js:null;break;case Object:case Array:n=n==null?n:JSON.stringify(n)}return n},fromAttribute(n,r){let e=n;switch(r){case Boolean:e=n!==null;break;case Number:e=n===null?null:Number(n);break;case Object:case Array:try{e=JSON.parse(n)}catch{e=null}}return e}},dt=(n,r)=>!Gs(n,r),Br={attribute:!0,type:String,converter:qe,reflect:!1,useDefault:!1,hasChanged:dt};Symbol.metadata??=Symbol("metadata"),at.litPropertyMetadata??=new WeakMap;var le=class extends HTMLElement{static addInitializer(r){this._$Ei(),(this.l??=[]).push(r)}static get observedAttributes(){return this.finalize(),this._$Eh&&[...this._$Eh.keys()]}static createProperty(r,e=Br){if(e.state&&(e.attribute=!1),this._$Ei(),this.prototype.hasOwnProperty(r)&&((e=Object.create(e)).wrapped=!0),this.elementProperties.set(r,e),!e.noAccessor){let t=Symbol(),s=this.getPropertyDescriptor(r,t,e);s!==void 0&&Ks(this.prototype,r,s)}}static getPropertyDescriptor(r,e,t){let{get:s,set:i}=Qs(this.prototype,r)??{get(){return this[e]},set(a){this[e]=a}};return{get:s,set(a){let l=s?.call(this);i?.call(this,a),this.requestUpdate(r,l,t)},configurable:!0,enumerable:!0}}static getPropertyOptions(r){return this.elementProperties.get(r)??Br}static _$Ei(){if(this.hasOwnProperty(We("elementProperties")))return;let r=Zs(this);r.finalize(),r.l!==void 0&&(this.l=[...r.l]),this.elementProperties=new Map(r.elementProperties)}static finalize(){if(this.hasOwnProperty(We("finalized")))return;if(this.finalized=!0,this._$Ei(),this.hasOwnProperty(We("properties"))){let e=this.properties,t=[...Ys(e),...Xs(e)];for(let s of t)this.createProperty(s,e[s])}let r=this[Symbol.metadata];if(r!==null){let e=litPropertyMetadata.get(r);if(e!==void 0)for(let[t,s]of e)this.elementProperties.set(t,s)}this._$Eh=new Map;for(let[e,t]of this.elementProperties){let s=this._$Eu(e,t);s!==void 0&&this._$Eh.set(s,e)}this.elementStyles=this.finalizeStyles(this.styles)}static finalizeStyles(r){let e=[];if(Array.isArray(r)){let t=new Set(r.flat(1/0).reverse());for(let s of t)e.unshift(Wt(s))}else r!==void 0&&e.push(Wt(r));return e}static _$Eu(r,e){let t=e.attribute;return t===!1?void 0:typeof t=="string"?t:typeof r=="string"?r.toLowerCase():void 0}constructor(){super(),this._$Ep=void 0,this.isUpdatePending=!1,this.hasUpdated=!1,this._$Em=null,this._$Ev()}_$Ev(){this._$ES=new Promise(r=>this.enableUpdating=r),this._$AL=new Map,this._$E_(),this.requestUpdate(),this.constructor.l?.forEach(r=>r(this))}addController(r){(this._$EO??=new Set).add(r),this.renderRoot!==void 0&&this.isConnected&&r.hostConnected?.()}removeController(r){this._$EO?.delete(r)}_$E_(){let r=new Map,e=this.constructor.elementProperties;for(let t of e.keys())this.hasOwnProperty(t)&&(r.set(t,this[t]),delete this[t]);r.size>0&&(this._$Ep=r)}createRenderRoot(){let r=this.shadowRoot??this.attachShadow(this.constructor.shadowRootOptions);return Fr(r,this.constructor.elementStyles),r}connectedCallback(){this.renderRoot??=this.createRenderRoot(),this.enableUpdating(!0),this._$EO?.forEach(r=>r.hostConnected?.())}enableUpdating(r){}disconnectedCallback(){this._$EO?.forEach(r=>r.hostDisconnected?.())}attributeChangedCallback(r,e,t){this._$AK(r,t)}_$ET(r,e){let t=this.constructor.elementProperties.get(r),s=this.constructor._$Eu(r,t);if(s!==void 0&&t.reflect===!0){let i=(t.converter?.toAttribute!==void 0?t.converter:qe).toAttribute(e,t.type);this._$Em=r,i==null?this.removeAttribute(s):this.setAttribute(s,i),this._$Em=null}}_$AK(r,e){let t=this.constructor,s=t._$Eh.get(r);if(s!==void 0&&this._$Em!==s){let i=t.getPropertyOptions(s),a=typeof i.converter=="function"?{fromAttribute:i.converter}:i.converter?.fromAttribute!==void 0?i.converter:qe;this._$Em=s;let l=a.fromAttribute(e,i.type);this[s]=l??this._$Ej?.get(s)??l,this._$Em=null}}requestUpdate(r,e,t,s=!1,i){if(r!==void 0){let a=this.constructor;if(s===!1&&(i=this[r]),t??=a.getPropertyOptions(r),!((t.hasChanged??dt)(i,e)||t.useDefault&&t.reflect&&i===this._$Ej?.get(r)&&!this.hasAttribute(a._$Eu(r,t))))return;this.C(r,e,t)}this.isUpdatePending===!1&&(this._$ES=this._$EP())}C(r,e,{useDefault:t,reflect:s,wrapped:i},a){t&&!(this._$Ej??=new Map).has(r)&&(this._$Ej.set(r,a??e??this[r]),i!==!0||a!==void 0)||(this._$AL.has(r)||(this.hasUpdated||t||(e=void 0),this._$AL.set(r,e)),s===!0&&this._$Em!==r&&(this._$Eq??=new Set).add(r))}async _$EP(){this.isUpdatePending=!0;try{await this._$ES}catch(e){Promise.reject(e)}let r=this.scheduleUpdate();return r!=null&&await r,!this.isUpdatePending}scheduleUpdate(){return this.performUpdate()}performUpdate(){if(!this.isUpdatePending)return;if(!this.hasUpdated){if(this.renderRoot??=this.createRenderRoot(),this._$Ep){for(let[s,i]of this._$Ep)this[s]=i;this._$Ep=void 0}let t=this.constructor.elementProperties;if(t.size>0)for(let[s,i]of t){let{wrapped:a}=i,l=this[s];a!==!0||this._$AL.has(s)||l===void 0||this.C(s,void 0,i,l)}}let r=!1,e=this._$AL;try{r=this.shouldUpdate(e),r?(this.willUpdate(e),this._$EO?.forEach(t=>t.hostUpdate?.()),this.update(e)):this._$EM()}catch(t){throw r=!1,this._$EM(),t}r&&this._$AE(e)}willUpdate(r){}_$AE(r){this._$EO?.forEach(e=>e.hostUpdated?.()),this.hasUpdated||(this.hasUpdated=!0,this.firstUpdated(r)),this.updated(r)}_$EM(){this._$AL=new Map,this.isUpdatePending=!1}get updateComplete(){return this.getUpdateComplete()}getUpdateComplete(){return this._$ES}shouldUpdate(r){return!0}update(r){this._$Eq&&=this._$Eq.forEach(e=>this._$ET(e,this[e])),this._$EM()}updated(r){}firstUpdated(r){}};le.elementStyles=[],le.shadowRootOptions={mode:"open"},le[We("elementProperties")]=new Map,le[We("finalized")]=new Map,ei?.({ReactiveElement:le}),(at.reactiveElementVersions??=[]).push("2.1.2");var Yt=globalThis,zr=n=>n,lt=Yt.trustedTypes,Dr=lt?lt.createPolicy("lit-html",{createHTML:n=>n}):void 0,qr="$lit$",ve=`lit$${Math.random().toFixed(9).slice(2)}$`,Ur="?"+ve,ti=`<${Ur}>`,_e=document,je=()=>_e.createComment(""),Ge=n=>n===null||typeof n!="object"&&typeof n!="function",Xt=Array.isArray,ri=n=>Xt(n)||typeof n?.[Symbol.iterator]=="function",qt=`[ 	
\f\r]`,Ue=/<(?:(!--|\/[^a-zA-Z])|(\/?[a-zA-Z][^>\s]*)|(\/?$))/g,Or=/-->/g,Nr=/>/g,we=RegExp(`>|${qt}(?:([^\\s"'>=/]+)(${qt}*=${qt}*(?:[^ 	
\f\r"'\`<>=]|("|')|))|$)`,"g"),Hr=/'/g,Vr=/"/g,jr=/^(?:script|style|textarea|title)$/i,Zt=n=>(r,...e)=>({_$litType$:n,strings:r,values:e}),o=Zt(1),W=Zt(2),Ca=Zt(3),ne=Symbol.for("lit-noChange"),c=Symbol.for("lit-nothing"),Wr=new WeakMap,$e=_e.createTreeWalker(_e,129);function Gr(n,r){if(!Xt(n)||!n.hasOwnProperty("raw"))throw Error("invalid template strings array");return Dr!==void 0?Dr.createHTML(r):r}var ni=(n,r)=>{let e=n.length-1,t=[],s,i=r===2?"<svg>":r===3?"<math>":"",a=Ue;for(let l=0;l<e;l++){let d=n[l],p,f,g=-1,v=0;for(;v<d.length&&(a.lastIndex=v,f=a.exec(d),f!==null);)v=a.lastIndex,a===Ue?f[1]==="!--"?a=Or:f[1]!==void 0?a=Nr:f[2]!==void 0?(jr.test(f[2])&&(s=RegExp("</"+f[2],"g")),a=we):f[3]!==void 0&&(a=we):a===we?f[0]===">"?(a=s??Ue,g=-1):f[1]===void 0?g=-2:(g=a.lastIndex-f[2].length,p=f[1],a=f[3]===void 0?we:f[3]==='"'?Vr:Hr):a===Vr||a===Hr?a=we:a===Or||a===Nr?a=Ue:(a=we,s=void 0);let m=a===we&&n[l+1].startsWith("/>")?" ":"";i+=a===Ue?d+ti:g>=0?(t.push(p),d.slice(0,g)+qr+d.slice(g)+ve+m):d+ve+(g===-2?l:m)}return[Gr(n,i+(n[e]||"<?>")+(r===2?"</svg>":r===3?"</math>":"")),t]},Ke=class n{constructor({strings:r,_$litType$:e},t){let s;this.parts=[];let i=0,a=0,l=r.length-1,d=this.parts,[p,f]=ni(r,e);if(this.el=n.createElement(p,t),$e.currentNode=this.el.content,e===2||e===3){let g=this.el.content.firstChild;g.replaceWith(...g.childNodes)}for(;(s=$e.nextNode())!==null&&d.length<l;){if(s.nodeType===1){if(s.hasAttributes())for(let g of s.getAttributeNames())if(g.endsWith(qr)){let v=f[a++],m=s.getAttribute(g).split(ve),y=/([.?@])?(.*)/.exec(v);d.push({type:1,index:i,name:y[2],strings:m,ctor:y[1]==="."?jt:y[1]==="?"?Gt:y[1]==="@"?Kt:Ie}),s.removeAttribute(g)}else g.startsWith(ve)&&(d.push({type:6,index:i}),s.removeAttribute(g));if(jr.test(s.tagName)){let g=s.textContent.split(ve),v=g.length-1;if(v>0){s.textContent=lt?lt.emptyScript:"";for(let m=0;m<v;m++)s.append(g[m],je()),$e.nextNode(),d.push({type:2,index:++i});s.append(g[v],je())}}}else if(s.nodeType===8)if(s.data===Ur)d.push({type:2,index:i});else{let g=-1;for(;(g=s.data.indexOf(ve,g+1))!==-1;)d.push({type:7,index:i}),g+=ve.length-1}i++}}static createElement(r,e){let t=_e.createElement("template");return t.innerHTML=r,t}};function Ce(n,r,e=n,t){if(r===ne)return r;let s=t!==void 0?e._$Co?.[t]:e._$Cl,i=Ge(r)?void 0:r._$litDirective$;return s?.constructor!==i&&(s?._$AO?.(!1),i===void 0?s=void 0:(s=new i(n),s._$AT(n,e,t)),t!==void 0?(e._$Co??=[])[t]=s:e._$Cl=s),s!==void 0&&(r=Ce(n,s._$AS(n,r.values),s,t)),r}var Ut=class{constructor(r,e){this._$AV=[],this._$AN=void 0,this._$AD=r,this._$AM=e}get parentNode(){return this._$AM.parentNode}get _$AU(){return this._$AM._$AU}u(r){let{el:{content:e},parts:t}=this._$AD,s=(r?.creationScope??_e).importNode(e,!0);$e.currentNode=s;let i=$e.nextNode(),a=0,l=0,d=t[0];for(;d!==void 0;){if(a===d.index){let p;d.type===2?p=new Qe(i,i.nextSibling,this,r):d.type===1?p=new d.ctor(i,d.name,d.strings,this,r):d.type===6&&(p=new Qt(i,this,r)),this._$AV.push(p),d=t[++l]}a!==d?.index&&(i=$e.nextNode(),a++)}return $e.currentNode=_e,s}p(r){let e=0;for(let t of this._$AV)t!==void 0&&(t.strings!==void 0?(t._$AI(r,t,e),e+=t.strings.length-2):t._$AI(r[e])),e++}},Qe=class n{get _$AU(){return this._$AM?._$AU??this._$Cv}constructor(r,e,t,s){this.type=2,this._$AH=c,this._$AN=void 0,this._$AA=r,this._$AB=e,this._$AM=t,this.options=s,this._$Cv=s?.isConnected??!0}get parentNode(){let r=this._$AA.parentNode,e=this._$AM;return e!==void 0&&r?.nodeType===11&&(r=e.parentNode),r}get startNode(){return this._$AA}get endNode(){return this._$AB}_$AI(r,e=this){r=Ce(this,r,e),Ge(r)?r===c||r==null||r===""?(this._$AH!==c&&this._$AR(),this._$AH=c):r!==this._$AH&&r!==ne&&this._(r):r._$litType$!==void 0?this.$(r):r.nodeType!==void 0?this.T(r):ri(r)?this.k(r):this._(r)}O(r){return this._$AA.parentNode.insertBefore(r,this._$AB)}T(r){this._$AH!==r&&(this._$AR(),this._$AH=this.O(r))}_(r){this._$AH!==c&&Ge(this._$AH)?this._$AA.nextSibling.data=r:this.T(_e.createTextNode(r)),this._$AH=r}$(r){let{values:e,_$litType$:t}=r,s=typeof t=="number"?this._$AC(r):(t.el===void 0&&(t.el=Ke.createElement(Gr(t.h,t.h[0]),this.options)),t);if(this._$AH?._$AD===s)this._$AH.p(e);else{let i=new Ut(s,this),a=i.u(this.options);i.p(e),this.T(a),this._$AH=i}}_$AC(r){let e=Wr.get(r.strings);return e===void 0&&Wr.set(r.strings,e=new Ke(r)),e}k(r){Xt(this._$AH)||(this._$AH=[],this._$AR());let e=this._$AH,t,s=0;for(let i of r)s===e.length?e.push(t=new n(this.O(je()),this.O(je()),this,this.options)):t=e[s],t._$AI(i),s++;s<e.length&&(this._$AR(t&&t._$AB.nextSibling,s),e.length=s)}_$AR(r=this._$AA.nextSibling,e){for(this._$AP?.(!1,!0,e);r!==this._$AB;){let t=zr(r).nextSibling;zr(r).remove(),r=t}}setConnected(r){this._$AM===void 0&&(this._$Cv=r,this._$AP?.(r))}},Ie=class{get tagName(){return this.element.tagName}get _$AU(){return this._$AM._$AU}constructor(r,e,t,s,i){this.type=1,this._$AH=c,this._$AN=void 0,this.element=r,this.name=e,this._$AM=s,this.options=i,t.length>2||t[0]!==""||t[1]!==""?(this._$AH=Array(t.length-1).fill(new String),this.strings=t):this._$AH=c}_$AI(r,e=this,t,s){let i=this.strings,a=!1;if(i===void 0)r=Ce(this,r,e,0),a=!Ge(r)||r!==this._$AH&&r!==ne,a&&(this._$AH=r);else{let l=r,d,p;for(r=i[0],d=0;d<i.length-1;d++)p=Ce(this,l[t+d],e,d),p===ne&&(p=this._$AH[d]),a||=!Ge(p)||p!==this._$AH[d],p===c?r=c:r!==c&&(r+=(p??"")+i[d+1]),this._$AH[d]=p}a&&!s&&this.j(r)}j(r){r===c?this.element.removeAttribute(this.name):this.element.setAttribute(this.name,r??"")}},jt=class extends Ie{constructor(){super(...arguments),this.type=3}j(r){this.element[this.name]=r===c?void 0:r}},Gt=class extends Ie{constructor(){super(...arguments),this.type=4}j(r){this.element.toggleAttribute(this.name,!!r&&r!==c)}},Kt=class extends Ie{constructor(r,e,t,s,i){super(r,e,t,s,i),this.type=5}_$AI(r,e=this){if((r=Ce(this,r,e,0)??c)===ne)return;let t=this._$AH,s=r===c&&t!==c||r.capture!==t.capture||r.once!==t.once||r.passive!==t.passive,i=r!==c&&(t===c||s);s&&this.element.removeEventListener(this.name,this,t),i&&this.element.addEventListener(this.name,this,r),this._$AH=r}handleEvent(r){typeof this._$AH=="function"?this._$AH.call(this.options?.host??this.element,r):this._$AH.handleEvent(r)}},Qt=class{constructor(r,e,t){this.element=r,this.type=6,this._$AN=void 0,this._$AM=e,this.options=t}get _$AU(){return this._$AM._$AU}_$AI(r){Ce(this,r)}};var si=Yt.litHtmlPolyfillSupport;si?.(Ke,Qe),(Yt.litHtmlVersions??=[]).push("3.3.3");var Kr=(n,r,e)=>{let t=e?.renderBefore??r,s=t._$litPart$;if(s===void 0){let i=e?.renderBefore??null;t._$litPart$=s=new Qe(r.insertBefore(je(),i),i,void 0,e??{})}return s._$AI(n),s};var Jt=globalThis,w=class extends le{constructor(){super(...arguments),this.renderOptions={host:this},this._$Do=void 0}createRenderRoot(){let r=super.createRenderRoot();return this.renderOptions.renderBefore??=r.firstChild,r}update(r){let e=this.render();this.hasUpdated||(this.renderOptions.isConnected=this.isConnected),super.update(r),this._$Do=Kr(e,this.renderRoot,this.renderOptions)}connectedCallback(){super.connectedCallback(),this._$Do?.setConnected(!0)}disconnectedCallback(){super.disconnectedCallback(),this._$Do?.setConnected(!1)}render(){return ne}};w._$litElement$=!0,w.finalized=!0,Jt.litElementHydrateSupport?.({LitElement:w});var ii=Jt.litElementPolyfillSupport;ii?.({LitElement:w});(Jt.litElementVersions??=[]).push("4.2.2");var I=$`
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
`,ct=$`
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
`,Qr=$`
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
`;var oi=Object.freeze({"--vscode-font-family":'system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif',"--vscode-font-size":"13px","--vscode-editor-font-family":"ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace","--vscode-editor-background":"#FFFFFF","--vscode-sideBar-background":"#F8FAFC","--vscode-editorWidget-background":"#F8FAFC","--vscode-menu-background":"#FFFFFF","--vscode-menu-foreground":"#0F172A","--vscode-menu-border":"#E2E8F0","--vscode-menu-selectionBackground":"#F1F5F9","--vscode-menu-selectionForeground":"#0F172A","--vscode-foreground":"#0F172A","--vscode-descriptionForeground":"#475569","--vscode-widget-border":"#E2E8F0","--vscode-panel-border":"#E2E8F0","--vscode-focusBorder":"#0B4F4A","--vscode-button-background":"#0B4F4A","--vscode-button-foreground":"#FFFFFF","--vscode-button-hoverBackground":"#093E3A","--vscode-button-secondaryBackground":"#F8FAFC","--vscode-button-secondaryForeground":"#0F172A","--vscode-button-secondaryHoverBackground":"#E2E8F0","--vscode-badge-background":"#F1F5F9","--vscode-badge-foreground":"#0F172A","--vscode-input-background":"#FFFFFF","--vscode-input-foreground":"#0F172A","--vscode-input-border":"#CBD5E1","--vscode-list-hoverBackground":"#F1F5F9","--vscode-editor-inactiveSelectionBackground":"#E2E8F0","--vscode-textLink-foreground":"#0B4F4A","--vscode-textLink-activeForeground":"#093E3A","--vscode-textBlockQuote-background":"#F8FAFC","--vscode-textCodeBlock-background":"#F8FAFC","--vscode-charts-purple":"#6D28D9","--vscode-charts-blue":"#0B4F4A","--vscode-charts-orange":"#B45309","--vscode-charts-green":"#047857","--vscode-errorForeground":"#B91C1C","--vscode-editorWarning-foreground":"#B45309","--vscode-editorInfo-foreground":"#0B4F4A","--vscode-widget-shadow":"rgba(15, 23, 42, 0.08)"}),Wa=`:root {
${Object.entries(oi).map(([n,r])=>`  ${n}: ${r};`).join(`
`)}
}`;var Re=class extends Error{constructor(r,e){super(r),this.name="EscurelRpcError",this.code=e}};function Yr(n){return n!==null&&typeof n=="object"?n:void 0}function pt(n,r="The request failed."){if(n instanceof Re)return n;if(typeof n=="string")return new Re(n||r);let e=Yr(n),t=[Yr(e?.data)?.code,e?.code].find(i=>typeof i=="string"&&i!==""),s=typeof e?.message=="string"&&e.message?e.message:r;return new Re(s,t)}function K(n){return n instanceof Error?n.message:String(n)}function ai(n){if(!(n.label_skill!=="escurel:run-control-result"||!n.body))try{let r=JSON.parse(n.body);if(!r||typeof r!="object")return;let e=r;if(typeof e.action!="string"||typeof e.outcome!="string")return;let t=n.provenance?.control;return{action:e.action,outcome:e.outcome,runId:typeof e.run_id=="string"?e.run_id:null,detail:typeof e.detail=="string"?e.detail:null,newRunId:typeof e.new_run_id=="string"?e.new_run_id:void 0,requestEventId:typeof t?.request_event_id=="string"?t.request_event_id:void 0}}catch{return}}function Ye(n){switch(n.outcome){case"cancelled":return"Run cancelled.";case"injected":return"Message sent. The agent reads it as its next turn.";case"unsupported":return`This agent${n.detail?` (${n.detail})`:""} cannot take a message while it runs.`;case"not_live":return`That run is not running any more${n.detail?` (${n.detail})`:""}.`;case"requeued":{let r=n.action==="retry"?"Retried":"Requeued";return n.newRunId?`${r}; a new run has started.`:`${r}.`}case"paused":return"Agents paused.";case"resumed":return"Agents resumed.";case"refused":return n.detail?`The runner refused: ${n.detail}.`:"The runner refused that request.";default:return n.outcome}}function di(n,r){for(let e of n){let t=ai(e);if(t?.action===r.action&&t.requestEventId===r.eventId&&(!r.runId||t.runId===r.runId))return t}}async function Xr(n,r,e=5){let t;for(let s=0;s<e;s+=1){let{events:i,next_cursor:a,has_more:l}=await n(t),d=di(i,r);if(d)return d;if(!l||!a)return;t=a}}async function Zr(n){let r=n.now()+n.timeoutMs,e=!1;for(;!n.cancelled()&&n.now()<r;){try{let t=await n.find();if(e=!1,t!==void 0)return{kind:"result",result:t}}catch{e=!0}if(n.cancelled())break;await n.sleep(n.intervalMs)}return n.cancelled()?{kind:"cancelled"}:{kind:"timeout",lookupFailed:e}}function li(n,r){return r&&(n===9||n===10)?!1:n<=31||n>=127&&n<=159||n>=8203&&n<=8207||n>=8234&&n<=8238||n>=8288&&n<=8292||n>=8294&&n<=8297||n===65279}function er(n,r){let e="";for(let t of n)li(t.codePointAt(0),r)||(e+=t);return e}function k(n,r=400){n.length>r*8&&(n=n.slice(0,r*8));let e=er(n.replace(/[\t\n\r]+/g," "),!1).replace(/\s+/g," ").trim(),t=[...e];return t.length<=r?e:`${t.slice(0,r-1).join("")}\u2026`}function ce(n,r=4e3){n.length>r*4&&(n=n.slice(0,r*4));let e=[...er(n.replace(/\r\n?/g,`
`),!0)];return e.length<=r?e.join(""):e.slice(0,r).join("")}function Jr(n,r=400){return[...er(n.length>r*4?n.slice(0,r*4):n,!1)].slice(0,r).join("")}function tr(n){return n.split("/").pop().replace(/\.md$/,"")}function z(n,r){let e=tr(n);if(r)return k(e.startsWith(`${r}__`)?e.slice(r.length+2):e,160);let t=e.indexOf("__");return k(t>=0?e.slice(t+2):e,160)}var rr=8192;function ci(n,r){let e=(r??"").trim().toLowerCase(),t=n?.harnesses?.find(s=>s.name.trim().toLowerCase()===e);return typeof t?.supports_inject=="boolean"?t.supports_inject:void 0}function en(n){if(n.status!=="running")return;let r=n.harness?.trim();if(!r)return{available:!1,reason:"This run does not say which agent runs it, so it cannot be steered from here."};switch(ci(n.heldBy,r)){case!0:return{available:!0};case!1:return{available:!1,reason:`The ${r} agent cannot take a message while it runs.`};case void 0:return{available:!0,hint:`Whether the ${r} agent can take a message is not known here; the runner says if it cannot.`}}}function Xe(n){if(!n.trim())return"Write a message first.";if(new TextEncoder().encode(n).length>rr)return"The message is too long: at most 8 KiB."}function tn(n){switch(n.kind){case"refused":return{sent:!1,message:n.message};case"result":return{sent:n.result.outcome==="injected",message:Ye(n.result)};case"timeout":return{sent:!0,message:n.lookupFailed?"Sent, but the answer could not be read. The run shows the message if it arrived.":"Sent. The runner has not answered yet; the run shows the message when it arrives."};case"cancelled":return{sent:!1,message:"Not sent."}}}var pi="escurel:run-control",ui="escurel:run-control-result";function pe(n){let r=n.filter(i=>i.status==="online"),e=new Map,t=0,s=0;for(let i of r){t+=i.live_runs??0,s+=i.max_concurrent??0;for(let a of i.harnesses??[]){if(a.available===!1)continue;let l=a.name.trim().toLowerCase();if(!l)continue;let d=e.get(l);d?d.supports_inject!==!0&&a.supports_inject===!0&&e.set(l,a):e.set(l,a)}}return{onlineCount:r.length,onlineRunners:r,harnesses:[...e.values()],liveRuns:t,maxConcurrent:s}}function ut(n){let r=n.skill.trim();if(!r)throw new Error("A skill name is required to trigger a run.");let e=n.pageId?.trim(),t=n.harness?.trim(),s=n.title?.trim()||(e?z(e):"Started from the workbench"),i=n.body?.trim()||"Started from the workbench.";return{label_skill:r,...e?{instance_page_id:e}:{},source:"workbench",mime:"text/plain",title:s,body:i,provenance:{manual:{mode:n.mode,...t?{harness:t}:{}}}}}function rn(n){let r=n.skill.trim(),e=n.planRunId.trim();if(!r)throw new Error("A skill name is required to approve a plan.");if(!e)throw new Error("Approving a plan needs the plan run id.");let t=n.pageId?.trim(),s=n.harness?.trim();return{label_skill:r,...t?{instance_page_id:t}:{},source:"workbench",mime:"text/plain",title:t?z(t):"Started from the workbench",body:"Started from the workbench.",provenance:{manual:{mode:"run",...s?{harness:s}:{},approved_plan_run_id:e}}}}function hi(n){let r={action:n.action};if(n.action==="cancel"||n.action==="retry"||n.action==="inject"){let t=n.runId.trim();if(!t)throw new Error(`${n.action} needs the run (a run id)`);r.run_id=t}if(n.action==="inject"){let t=Xe(n.text);if(t)throw new Error(`inject needs a message: ${t}`);r.text=n.text}else if(n.action==="requeue"){let t=n.eventId.trim();if(!t)throw new Error("requeue needs the dead-lettered event (an event id)");r.event_id=t}let e=n.reason?.trim();return e&&(r.reason=e),{label_skill:pi,kind:"system",source:"workbench",mime:"application/json",body:JSON.stringify(r)}}async function ht(n,r,e={}){if(!n.captureEvent||!n.listEvents)return{kind:"refused",message:"Run controls are not exposed by this transport."};let t;try{t=(await n.captureEvent(hi(r))).event_id}catch(i){return{kind:"refused",message:i instanceof Error?i.message:String(i)}}let s="runId"in r?r.runId:void 0;return Zr({find:()=>Xr(i=>n.listEvents({label_skill:ui,newest_first:!0,include_system:!0,limit:50,...i?{cursor:i}:{}}),{eventId:t,action:r.action,...s?{runId:s}:{}}),now:e.now??Date.now,sleep:e.sleep??(i=>new Promise(a=>setTimeout(a,i))),timeoutMs:e.timeoutMs??3e4,intervalMs:e.intervalMs??500,cancelled:e.cancelled??(()=>!1)})}var nn="escurel-agent";function nr(n,r){let e=new Set(r),t=n.is_admin===!0||n.role==="admin",s=i=>e.has(i);return{isAdmin:t,subject:n.subject,...typeof n.tenant=="string"?{tenant:n.tenant}:{},...typeof n.workspace=="string"?{workspace:n.workspace}:{},...typeof n.service=="string"?{service:n.service}:{},availableTools:[...e].sort((i,a)=>i.localeCompare(a)),hasRuns:s("list_events")||s("list_lineage")||s("get_run_tool_calls"),hasChat:s("list_messages")&&s("append_message"),hasAgents:s("list_instances")&&(s("usage_report")||s("list_runtimes")||s("list_events")),hasRuntimes:s("list_runtimes"),hasBackends:t&&(s("list_credentials")||s("list_endpoints")||s("validate_bindings")||s("list_packs")),hasWebhooks:t&&s("admin_webhook_deliveries"),hasInbox:s("list_inbox"),hasCaptureEvent:s("capture_event"),hasAssignEvent:s("assign_event"),hasRunControl:s("capture_event")&&s("list_events")}}function sr(n){return Array.isArray(n)?n.flatMap(r=>typeof r=="string"?[{name:r}]:r&&typeof r=="object"&&typeof r.name=="string"?[r]:[]):n&&typeof n=="object"&&Array.isArray(n.tools)?sr(n.tools):[]}function sn(n){if(n&&typeof n=="object"){let r=n;if(r.isError){let t=(Array.isArray(r.content)?r.content:[]).find(i=>typeof i=="object"&&i!==null&&"text"in i&&typeof i.text=="string"),s=r.structuredContent;throw pt({message:t?.text,code:s?.code},"MCP tool call failed")}if("structuredContent"in r&&r.structuredContent!==void 0)return r.structuredContent;if(Array.isArray(r.content)){let e=r.content.find(t=>typeof t=="object"&&t!==null&&"text"in t&&typeof t.text=="string");if(e)try{return JSON.parse(e.text)}catch{return e.text}}}return n}function on(n,r,e){let t={skill_id:n};if(r&&(t.cursor=r),e){let s=Object.entries(e);s[0]&&(t.frontmatter_key=s[0][0],t.frontmatter_value=s[0][1])}return t}function an(n="both"){return n==="inbound"||n==="in"?"in":n==="outbound"||n==="out"?"out":"both"}function dn(n,r){if(r&&typeof r=="object"){let e=r;if(Array.isArray(e.edges)){let i=[],a=[];for(let l of e.edges){if(!l||typeof l!="object")continue;let d=typeof l.src_page=="string"?l.src_page:void 0,p=typeof l.dst_page=="string"?l.dst_page:void 0,f=typeof l.link_skill=="string"?l.link_skill:void 0;p===n&&d&&d!==n?i.push({page_id:d,skill:f,direction:"inbound",link_type:"wikilink"}):d===n&&p?a.push({page_id:p,skill:f,direction:"outbound",link_type:"wikilink"}):d&&d!==n?i.push({page_id:d,skill:f,direction:"inbound",link_type:"wikilink"}):p&&p!==n&&a.push({page_id:p,skill:f,direction:"outbound",link_type:"wikilink"})}return{page_id:n,inbound:i,outbound:a}}let t=Array.isArray(e.inbound)?e.inbound:Array.isArray(e.backlinks)?e.backlinks:[],s=Array.isArray(e.outbound)?e.outbound:Array.isArray(e.links)?e.links:[];return{page_id:typeof e.page_id=="string"?e.page_id:n,inbound:t,outbound:s}}return{page_id:n,inbound:[],outbound:[]}}async function ln(n){if(n.getCapabilities)return n.getCapabilities();let[r,e]=await Promise.all([n.whoami().catch(()=>({subject:"local",is_admin:!1})),n.listTools().catch(()=>[])]);return nr(r,e)}function gi(){let r=globalThis.__TAURI__?.core?.invoke;if(!r)throw new Error("window.__TAURI__.core.invoke is not available");return r}var ue=class{constructor(r){this.workspace=r.workspace,this.invoke=r.invoke??gi()}async rpc(r){try{return await this.invoke("mcp_call_cmd",r)}catch(e){throw pt(e,"The Escurel daemon did not answer.")}}async callTool(r,e={}){let t=await this.rpc({workspace:this.workspace,method:"tools/call",params:{name:r,arguments:e}});return sn(t)}whoami(){return this.callTool("whoami")}async listTools(){return(await this.listToolDescriptors()).map(r=>r.name)}async listToolDescriptors(){let r=await this.rpc({workspace:this.workspace,method:"tools/list",params:{}});return sr(r)}async getCapabilities(){let[r,e]=await Promise.all([this.whoami().catch(()=>({subject:"local",is_admin:!1})),this.listTools().catch(()=>[])]);return nr(r,e)}async listSkills(){let r=await this.callTool("list_skills");return Array.isArray(r)?r:r?.skills??[]}listInstances(r,e,t){return this.callTool("list_instances",on(r,e,t))}expand(r,e,t,s){let i={page_id:r};return e!==void 0&&(i.full=e),t!==void 0&&(i.raw=t),s&&(i.render_viz=!0),this.callTool("expand",i)}search(r){return this.callTool("search",{q:r})}resolve(r){return this.callTool("resolve",{wikilink:r})}async neighbours(r,e="both"){let t=await this.callTool("neighbours",{page_id:r,direction:an(e)});return dn(r,t)}updatePage(r,e,t,s){return this.callTool("update_page",{page_id:r,content:e,base_sha256:t})}deletePage(r){return this.callTool("delete_page",{page_id:r})}async listDrafts(){let r=await this.callTool("list_drafts");return Array.isArray(r)?r:r?.drafts??[]}async getDraft(r){let e=await this.callTool("get_draft",{draft_id:r});return"draft"in e?e.draft:e}diffDraft(r){return this.callTool("diff_draft",{draft_id:r})}promoteDraft(r){return this.callTool("promote_draft",{draft_id:r})}discardDraft(r){return this.callTool("discard_draft",{draft_id:r})}async listAgents(){return(await this.callTool("list_instances",{skill_id:nn,limit:100}))?.instances??[]}usageReport(r){return this.callTool("usage_report",{...r})}listRuntimes(){return this.callTool("list_runtimes",{})}listEvents(r){return this.callTool("list_events",{...r})}listInbox(r={}){return this.callTool("list_inbox",{...r})}captureEvent(r){return this.callTool("capture_event",{...r})}assignEvent(r,e){return this.callTool("assign_event",{event_id:r,instance_page_id:e})}sendRunControl(r,e){return ht(this,r,e)}listLineage(r){return this.callTool("list_lineage",{...r})}getRunToolCalls(r){return this.callTool("get_run_tool_calls",{...r})}fetchRunTranscript(r){return this.callTool("fetch_blob",{run_id:r})}listMessages(r){return this.callTool("list_messages",{...r})}appendMessage(r){return this.callTool("append_message",{...r})}listCredentials(){return this.callTool("list_credentials",{})}listEndpoints(){return this.callTool("list_endpoints",{})}validateEndpoints(){return this.callTool("validate_endpoints",{})}validateBindings(){return this.callTool("validate_bindings",{})}queryInstance(r){return this.callTool("query_instance",{...r})}listPacks(){return this.callTool("list_packs",{})}listWebhookDeliveries(r){return this.callTool("admin_webhook_deliveries",r!==void 0?{limit:r}:{})}};var fi={attribute:!0,type:String,converter:qe,reflect:!1,hasChanged:dt},mi=(n=fi,r,e)=>{let{kind:t,metadata:s}=e,i=globalThis.litPropertyMetadata.get(s);if(i===void 0&&globalThis.litPropertyMetadata.set(s,i=new Map),t==="setter"&&((n=Object.create(n)).wrapped=!0),i.set(e.name,n),t==="accessor"){let{name:a}=e;return{set(l){let d=r.get.call(this);r.set.call(this,l),this.requestUpdate(a,d,n,!0,l)},init(l){return l!==void 0&&this.C(a,void 0,n,l),l}}}if(t==="setter"){let{name:a}=e;return function(l){let d=this[a];r.call(this,l),this.requestUpdate(a,d,n,!0,l)}}throw Error("Unsupported decorator location: "+t)};function b(n){return(r,e)=>typeof e=="object"?mi(n,r,e):((t,s,i)=>{let a=s.hasOwnProperty(i);return s.constructor.createProperty(i,t),a?Object.getOwnPropertyDescriptor(s,i):void 0})(n,r,e)}function h(n){return b({...n,state:!0,attribute:!1})}function ft(n){let r=[];for(let e of n??[])e.kind!=="event"||!e.event||!e.label.trim()||r.push({skill:k(e.event,100),label:k(e.label,80)});return r}var cn=200,vi=40,ir=500,bi=100,xi=50,yi=4e3;function vt(n){return n==null?"":typeof n=="string"?k(n,ir):typeof n=="number"||typeof n=="boolean"?String(n):k(JSON.stringify(n)??"",ir)}var mt=n=>n&&typeof n=="object"&&!Array.isArray(n)?n:void 0;function ki(n){let r=mt(n);return r?{code:typeof r.code=="string"?r.code:"source_unavailable",message:typeof r.message=="string"?k(r.message,ir):vt(n)}:{code:"source_unavailable",message:vt(n)}}function pn(n,r){if(r==="document"){let i=n.blocks??[],a=i.slice(0,xi).map(d=>({anchor:k(String(d.anchor),80),text:ce(String(d.content),yi)})),l=typeof n.chunks_total=="number"?n.chunks_total:i.length;return{kind:"document",readOnly:!0,chunks:a,total:l,truncated:n.chunks_truncated===!0||l>a.length}}let e=mt(n.backend_projection);if(!e)return;let t=typeof e.view=="string"?e.view:typeof e.source=="string"?e.source:"";if(e.issue!==void 0)return{kind:"issue",readOnly:!0,source:t,...ki(e.issue)};if(Array.isArray(e.rows)){let i=e.rows.length>cn,a=e.rows.slice(0,cn).map(d=>mt(d)??{}),l=[];for(let d of a)for(let p of Object.keys(d))l.length<vi&&!l.includes(p)&&l.push(p);return{kind:"rows",readOnly:!0,source:t,columns:l.map(d=>k(d,80)),rows:a.map(d=>l.map(p=>vt(d[p]))),truncated:e.truncated===!0||i}}let s=mt(e.fields);if(s)return{kind:"fields",readOnly:!0,source:t,fields:Object.entries(s).slice(0,bi).map(([i,a])=>({name:k(i,80),value:vt(a)}))}}function bt(n){switch(n){case"markdown":return"Pages in this knowledge base";case"sql_view":return"SQL table";case"openapi":return"REST API";case"mcp":return"MCP tool";case"document":return"Uploaded documents";default:return n}}function un(n){let r=/^P(?:(\d+)Y)?(?:(\d+)M)?(?:(\d+)W)?(?:(\d+)D)?(?:T(?:(\d+)H)?(?:(\d+)M)?)?$/.exec(n.trim());if(!r||n.trim()==="P"||n.trim().endsWith("T"))return;let t=["year","month","week","day","hour","minute"].map((s,i)=>{let a=Number(r[i+1]??0);return a>0?`${a} ${s}${a===1?"":"s"}`:""}).filter(Boolean);return t.length?t.join(" "):void 0}var xt=864e5;function wi(n){let r=/^P(?:(\d+)Y)?(?:(\d+)M)?(?:(\d+)W)?(?:(\d+)D)?(?:T(?:(\d+)H)?(?:(\d+)M)?(?:(\d+)S)?)?$/.exec(n.trim());if(!r||n.trim()==="P"||n.trim().endsWith("T"))return;let e=t=>Number(r[t]??0);return e(1)*365*xt+e(2)*30*xt+e(3)*7*xt+e(4)*xt+e(5)*36e5+e(6)*6e4+e(7)*1e3}var gn=/^\d{4}-\d{2}-\d{2}$/,hn=n=>{if(!n)return;let r=Date.parse(gn.test(n.trim())?`${n.trim()}T00:00:00Z`:n);return Number.isNaN(r)?void 0:r};function yt(n,r){let e=[],t=f=>typeof f=="string"?k(f,80):"",s=t(n.verified),i=t(n.generated),a=t(n.status),l=t(n.stale_after),d=!1;if(l){let f=wi(l),g=hn(s);if(f!==void 0&&g!==void 0)d=g+f<r;else if(f===void 0){let v=hn(l);v!==void 0&&(d=v<r)}}d&&e.push("stale"),s&&e.push(`verified ${s}`),i&&e.push(gn.test(i)?`generated ${i}`:`generated by ${i}`),a&&e.push(`status ${a}`),l&&e.push(`stale after ${un(l)??l}`);let p=Array.isArray(n.sources)?n.sources.length:0;return p&&e.push(`${p} ${p===1?"source":"sources"}`),{facts:e,stale:d}}var kt=n=>typeof n=="object"&&n!==null&&!Array.isArray(n);function fn(n){if(!kt(n)||n.instances!=="rows")return;let r=kt(n.linked)?n.linked:{},e=kt(n.issue)?n.issue:typeof n.issue=="string"?{code:"source_unavailable",message:n.issue}:void 0,t={sourceFields:kt(n.source)?Object.keys(n.source):[],linked:{enabled:r.enabled===!0,exists:r.exists===!0,orphan:r.orphan===!0}};return typeof n.fetched_at=="string"&&(t.fetchedAt=n.fetched_at),n.trust==="external"&&(t.external=n.kind==="mcp"?"MCP":"REST"),(n.trust==="external"||n.writable_via==="write_back")&&(typeof n.etag=="string"&&(t.etag=n.etag),Array.isArray(n.writable_columns)&&(t.writableColumns=n.writable_columns.filter(s=>typeof s=="string"))),e&&typeof e.code=="string"&&typeof e.message=="string"&&(t.issue={code:e.code,message:e.message}),t}function wt(n,r){if(!n)return!1;if(n.sourceFields.includes(r.name))return!0;let e=n.issue?.code==="source_unavailable"&&n.sourceFields.length===0,t=r.value===void 0||r.value===null||r.display==="";return e&&t}var $i=new Set(["kind","type","skill","id","backend_ref"]),_i=["title","name","subject","label"];function Ze(n){let r=n.replace(/[-_]+/g," ").trim();return r.charAt(0).toUpperCase()+r.slice(1)}function mn(n,r,e=Date.now()){let t=n.frontmatter??{},s=yt(r,e),i=n.page?.slug??n.page?.page_id.split("/").pop()?.replace(/\.md$/,"")??"",a=_i.map(m=>t[m]).find(m=>typeof m=="string"&&m.trim())??i,d=(r.fields?.length?r.fields:Object.keys(t).filter(m=>!$i.has(m)).map(m=>({name:m,kind:"string",required:!1}))).map(m=>Ii(m,t[m.name])),p=typeof t.summary=="string"?t.summary:void 0,f=r.autonomy==="auto"||r.autonomy==="confirm"?r.autonomy:"review",g=ft(r.actions).filter(m=>m.skill==="evolve_validate"?t.next_validation_action==="evolve_validate_winner"&&(t.status==="completed"||t.status==="finished")&&typeof t.best_program_id=="number"&&Number.isSafeInteger(t.best_program_id)&&!!n.content_sha256:m.skill==="evolve_publish_candidate"?t.next_candidate_action==="evolve_publish_candidate"&&t.status==="passed"&&t.effective_passed===!0&&typeof t.winner_program_id=="number"&&Number.isSafeInteger(t.winner_program_id)&&typeof t.report_sha256=="string"&&/^[a-f0-9]{64}$/i.test(t.report_sha256)&&!!n.content_sha256:m.skill==="evolve_compare"?t.status==="requested"&&t.next_comparison_action==="evolve_compare"&&typeof t.experiment=="string"&&t.experiment!==""&&!!n.content_sha256:!0),v=fn(n.backend_projection);return{pageId:n.page?.page_id??"",contentSha256:n.content_sha256,title:a,skill:{id:r.id,description:r.description,summary:r.summary,autonomy:f,layer:r.layer,readOnly:r.layer!=="overlay",backend:r.backend.kind,...s.facts.length?{facts:s.facts}:{},...s.stale?{stale:!0}:{}},fields:d,...Ri(n,r),summary:p,body:n.body,lastWrittenBy:n.page?.last_written_by,editable:!1,actions:g,...v?{source:v}:{},...n.rendered_viz?.length?{renderedViz:n.rendered_viz}:{}}}function Ri(n,r){let e=pn(n,r.backend.kind);return{...e?{preview:e}:{},...r.resource?{resource:r.resource}:{}}}var Ti=/\[\[([A-Za-z0-9_.-]+)::([A-Za-z0-9_./-]+)(?:[#@|][^\]]*)?\]\]/g,Si=/^([A-Za-z0-9_.-]+)::([A-Za-z0-9_./-]+)$/;function Ci(n){let r=[],e=new Set,t=(i,a)=>{let l=`[[${i}::${a}]]`;e.has(l)||(e.add(l),r.push({skill:i,id:a,wikilink:l}))},s=(i,a)=>{if(Array.isArray(i))return void i.forEach(p=>s(p,!0));if(typeof i!="string")return;let l=[...i.matchAll(Ti)];if(l.length)return void l.forEach(p=>t(p[1],p[2]));let d=a?Si.exec(i.trim()):null;d&&t(d[1],d[2])};return s(n,!1),r}function Ii(n,r){let e=n.render??Ei(n.kind),t={name:n.name,label:n.label??n.name,kind:n.kind,render:e,required:n.required,value:r,display:Ai(n.kind,e,r),values:n.values},s=Ci(r);return s.length&&(t.links=s,t.display=s.map(i=>i.id).join(", ")),t}function Ei(n){switch(n){case"date":case"datetime":case"link":return n;case"enum":return"badge";default:return"text"}}function Ai(n,r,e){return e==null?"":n==="bool"||typeof e=="boolean"?e?"yes":"no":r==="money"&&typeof e=="number"?new Intl.NumberFormat("en-US",{minimumFractionDigits:2,maximumFractionDigits:2}).format(e):typeof e=="number"?String(e):typeof e=="string"?e:Array.isArray(e)&&e.every(t=>typeof t=="string"||typeof t=="number")?e.join(", "):JSON.stringify(e)}function $t(n){if(n==null)return"";if(typeof n=="string")return n;if(typeof n=="number"||typeof n=="boolean")return String(n);try{return JSON.stringify(n)}catch{return String(n)}}function vn(n){return n==null}function bn(n){let r=(n.frontmatter_changes??[]).map(t=>{let s=vn(t.from),i=vn(t.to);return s&&!i?{key:t.key,kind:"added",toText:$t(t.to)}:!s&&i?{key:t.key,kind:"removed",fromText:$t(t.from)}:{key:t.key,kind:"changed",fromText:$t(t.from),toText:$t(t.to)}}),e=(n.block_changes??[]).map(t=>({anchor:t.anchor||"(body)",kind:t.kind||"replace",preview:t.preview??"",truncated:[...t.preview??""].length>=280}));return{isNewPage:!n.exists,baseMoved:!!n.base_moved,frontmatterChanges:r,blockChanges:e,hasChanges:r.length>0||e.length>0,truncated:e.some(t=>t.truncated)}}var _t=new Set(["kind","skill","id","backend_ref","page_kind","base_version"]);function Pi(n){let r=String(n??"").replace(/^\uFEFF/,""),e=/^---\r?\n([\s\S]*?)\r?\n---(?:\r?\n|$)/.exec(r);return e?{frontmatter:e[1]??"",body:r.slice(e[0].length)}:{frontmatter:"",body:r}}function Mi(n){let r=n.trim();return r.length>=2&&r.startsWith('"')&&r.endsWith('"')?r.slice(1,-1).replace(/\\"/g,'"').replace(/\\\\/g,"\\"):r.length>=2&&r.startsWith("'")&&r.endsWith("'")?r.slice(1,-1).replace(/''/g,"'"):r}function Fi(n){if(!n)return[];let r=[],e=n.split(/\r?\n/);for(let t of e){if(!t.trim()||/^\s/.test(t)||t.trimStart().startsWith("#"))continue;let s=/^([A-Za-z0-9_-]+):[ \t]*(.*)$/.exec(t);if(!s)continue;let i=s[1]??"",a=Mi(s[2]??"");i&&a&&r.push({key:i,value:a})}return r}function Li(n){let r=n.trim().replace(/[_-]+/g," ");return r?r.charAt(0).toUpperCase()+r.slice(1):"Page"}function Bi(n,r){let e=r.find(i=>i.key==="skill")?.value;if(e)return e;let t=String(n??"").replace(/\\/g,"/").split("/").filter(Boolean),s=t.indexOf("instances");return s>=0&&t[s+1]?t[s+1]:"page"}function or(n){return n.toLowerCase().endsWith("_eur")?`${n.slice(0,-4).replace(/[_-]+/g," ").replace(/\b\w/g,r=>r.toUpperCase())} (EUR)`:n.replace(/[_-]+/g," ").replace(/\b\w/g,r=>r.toUpperCase())}function xn(n,r){if(!r)return"";if(n.toLowerCase().endsWith("_eur")){let e=r.trim().replace(/,/g,"");if(/^-?\d+(\.\d+)?$/.test(e)){let t=Number(e);if(Number.isFinite(t))return`\u20AC${t.toLocaleString("en-US",{maximumFractionDigits:2})}`}}return r}function zi(n){let r=n.toLowerCase();return r==="insert"||r==="add"||r==="added"?"Added":r==="delete"||r==="remove"||r==="removed"?"Removed":"Updated"}function Di(n){let r=String(n??"");return(r.replace(/\\/g,"/").split("/").pop()??r).replace(/\.md$/i,"")}function Oi(n){return n.kind==="changed"?`${n.key} (${n.fromText||"\u2014"} \u2192 ${n.toText||"\u2014"})`:n.kind==="added"?`${n.key}`:n.kind==="removed"?`removes ${n.key}`:n.key}function ar(n,r,e){let{frontmatter:t,body:s}=Pi(n.content??""),i=Fi(t),a=Bi(n.target_page_id,i),l=Li(a),d=i.find(S=>S.key==="title"||S.key==="name")?.value,p=/^#[ \t]+(.+)$/m.exec(s)?.[1]?.trim(),f=d||p||Di(n.target_page_id),g=r?bn(r):void 0,v=g?g.isNewPage:!n.base_sha256,m=!!g?.baseMoved,y=m?"conflict":v?"create":"update",F=m?"Merge check needed":v?`New ${l}`:`Update ${l}`,T=v?"Approve & Create":"Approve & Apply",L=i.find(S=>S.key==="summary")?.value?.trim(),B=!!(v&&L),N=[],E=[];if(g&&!v)for(let S of g.frontmatterChanges)_t.has(S.key)?N.push(S):E.push({key:S.key,label:or(S.key),kind:S.kind,fromText:S.fromText,toText:S.toText});else for(let S of i)S.key==="title"||S.key==="name"||B&&S.key==="summary"||(_t.has(S.key)?N.push({key:S.key,kind:"added",toText:S.value}):E.push({key:S.key,label:or(S.key),kind:"value",toText:S.value}));let j=(g?.blockChanges??[]).map(S=>({kind:S.kind,kindLabel:zi(S.kind),anchor:S.anchor==="(body)"?"Body text":or(S.anchor),preview:S.preview,truncated:S.truncated})),me;if(B&&L)me=L;else if(v){let S=E.length===0?"":` with ${E.length} field${E.length===1?"":"s"}`;me=`Creates a new ${l}${S}.`}else if(E.length===0&&j.length===0)me=e?`Updates ${e}.`:`Updates an existing ${l}.`;else{let S=[],nt=E.filter(Ht=>Ht.kind==="changed");nt.length===1?S.push(`Changes ${Oi(nt[0])}`):E.length>0&&S.push(`Updates ${E.length} field${E.length===1?"":"s"}`),j.length>0&&S.push(`${S.length?"and ":"Updates "}${j.length} section${j.length===1?"":"s"}`),me=`${S.join(" ")}.`}let rt=v?"preview":j.length>0||E.length>0?"changes":"preview";return{verdict:y,verdictLabel:F,approveLabel:T,headline:f,skillLabel:l,targetTitle:e,effectSummary:me,reason:(n.reason??"").trim(),isNewPage:v,baseMoved:m,truncated:!!g?.truncated,keyFields:E,boilerplateFields:N,renderedBody:s.trim(),blockChanges:j,defaultTab:rt}}var Ni=["JAN","FEB","MAR","APR","MAY","JUN","JUL","AUG","SEP","OCT","NOV","DEC"],Hi=["SUN","MON","TUE","WED","THU","FRI","SAT"],Vi=["Sun","Mon","Tue","Wed","Thu","Fri","Sat"],Wi=366;function Je(n,r,e,t){let s=new Set,i=a=>{let l=t?.indexOf(a.toUpperCase())??-1;return l>=0?l+(r===1?1:0):/^\d+$/.test(a)?Number(a):void 0};for(let a of n.split(",")){let[l,d]=a.split("/"),p=d===void 0?1:/^\d+$/.test(d)?Number(d):0;if(!l||p<1)return;let f,g;if(l==="*")[f,g]=[r,e];else if(l.includes("-")){let[v,m]=l.split("-");[f,g]=[i(v??""),i(m??"")]}else f=i(l),g=d===void 0?f:e;if(f===void 0||g===void 0||f<r||g>e||f>g)return;for(let v=f;v<=g;v+=p)s.add(v)}return{values:s,any:n.startsWith("*")}}function $n(n){let r=/^\s*(?:CRON_TZ=(\S+)\s+)?(.*?)\s*$/.exec(n);if(!r||!r[2])return;let e=r[1]??"UTC",t=r[2],s=t.split(/\s+/);if(s.length!==5)return{zone:e,expr:t};let[i,a,l,d,p]=[Je(s[0],0,59),Je(s[1],0,23),Je(s[2],1,31),Je(s[3],1,12,Ni),Je(s[4],0,7,Hi)];return!i||!a||!l||!d||!p?{zone:e,expr:t}:(p.values.has(7)&&p.values.add(0),{zone:e,expr:t,cron:{zone:e,expr:t,minute:i,hour:a,dom:l,month:d,dow:p}})}var _n=n=>["UTC","Etc/UTC","Z","GMT","Etc/GMT"].includes(n);function qi(n,r){let e=$n(n)?.cron;if(!e||!_n(e.zone))return;let t=new Date(r.getTime());t.setUTCSeconds(0,0);let s=Date.UTC(t.getUTCFullYear(),t.getUTCMonth(),t.getUTCDate()),i=[...e.hour.values].sort((l,d)=>l-d),a=[...e.minute.values].sort((l,d)=>l-d);for(let l=0;l<=Wi;l+=1){let d=new Date(s+l*864e5);if(!e.month.values.has(d.getUTCMonth()+1))continue;let p=e.dom.values.has(d.getUTCDate()),f=e.dow.values.has(d.getUTCDay());if(e.dom.any||e.dow.any?p&&f:p||f)for(let v of i)for(let m of a){let y=d.getTime()+v*36e5+m*6e4;if(y>r.getTime())return new Date(y)}}}var yn=n=>String(n).padStart(2,"0");function kn(n,r){let e=`${yn(n.getUTCHours())}:${yn(n.getUTCMinutes())} UTC`,t=Math.floor((Date.UTC(n.getUTCFullYear(),n.getUTCMonth(),n.getUTCDate())-Date.UTC(r.getUTCFullYear(),r.getUTCMonth(),r.getUTCDate()))/864e5);return t===0?e:t<7?`${Vi[n.getUTCDay()]} ${e}`:`${n.toISOString().slice(0,10)} ${e}`}var wn="schedule blocked";function Rn(n,r){let e=typeof n.schedule=="string"?k(n.schedule,120):"",t=e?$n(e):void 0;if(!t)return;if(n.schedule_invalid===!0)return{hint:wn,detail:`Schedule blocked: the schedule ${e} cannot be read, so the runner fires nothing. Fix the expression; validate names the problem.`};if(n.schedule_budget?.invalid===!0)return{hint:wn,detail:"Schedule blocked: schedule_budget.runs_per_day must be a positive integer, so the runner fires nothing."};let s=qi(e,r),i=n.schedule_budget?.runs_per_day,a=[`Runs on its own on the schedule ${t.expr} (${t.zone}).`,s?`Next run: ${s.toISOString().slice(0,10)} ${kn(s,s)}.`:t.cron&&!_n(t.zone)?"Next run not shown for zoned schedules.":"",typeof i=="number"&&i>0?`At most ${i} ${i===1?"run":"runs"} a day; a window past that is skipped and recorded.`:""].filter(Boolean).join(" ");return{hint:s?`scheduled \xB7 next ${kn(s,r)}`:"scheduled",detail:a}}var Tn=10,Ui=8;function et(n){let r=n.trim().toLowerCase();return r==="escurel"||r.startsWith("escurel-")}function ji(n){return n==="auto"?"applied without review":n==="confirm"?"agent asks you first":"wait for your approval"}function Gi(n){let r=[];return n.kind==="link"?r.push(n.target_skill?`link to ${k(n.target_skill,80)}`:"link"):n.kind==="enum"&&n.values?.length?r.push(`one of ${n.values.slice(0,50).map(e=>k(String(e),60)).join(", ")}`):r.push(k(String(n.kind),40)),(n.min!==void 0||n.max!==void 0)&&r.push(`${n.min??""}\u2026${n.max??""}`),r.join(", ")}function Ki(n){if(n.fields?.length)return n.fields.map(e=>({name:k(e.name,80),label:k(e.label?.trim()||Ze(e.name),80),required:e.required,detail:Gi(e),...e.description?{description:k(e.description,600)}:{}}));let r=new Set(n.required_frontmatter);return[...n.required_frontmatter,...n.optional_frontmatter].map(e=>({name:k(e,80),label:k(Ze(e),80),required:r.has(e),detail:"text"}))}function Qi(n){let r=n.frontmatter??{};for(let e of["title","name","subject","label"]){let t=r[e];if(typeof t=="string"&&t.trim())return k(t,160)}return z(n.page_id)}function Yi(n){return n==="inbox"?"waiting":n==="processed"?"done":n}function Sn(n){let r=n.at?Date.parse(n.at):NaN;return Number.isNaN(r)?0:r}function Cn(n,r,e,t=Date.now()){let s=yt(n,t),i=[];n.role&&i.push({label:"Role",value:k(n.role,80)}),n.folder&&i.push({label:"Folder",value:k(n.folder,200)}),n.tags?.length&&i.push({label:"Tags",value:k(n.tags.slice(0,30).join(", "),300)}),i.push({label:"Data from",value:bt(n.backend.kind),hint:"Where the records of this skill are stored or read from."}),i.push({label:"Agent changes",value:ji(n.autonomy),hint:"What happens to a change an agent proposes to a record of this skill (its autonomy setting)."}),n.layer!=="overlay"&&i.push({label:"Shared from",value:k(String(n.layer),40),hint:"This skill comes from a shared skill pack and is read-only here."}),n.resource&&i.push({label:"Describes",value:k(n.resource,300)});let a=Rn(n,new Date(t));a&&i.push({label:"Schedule",value:a.detail,hint:"The runner starts this skill by itself at these times; no event is needed."});let l=[...e].sort((d,p)=>Sn(p)-Sn(d)||p.event_id.localeCompare(d.event_id)).slice(0,Ui).map(d=>({rootEventId:d.root_event_id??d.event_id,...d.run_id?{runId:d.run_id}:{},title:k(d.title??"",160)||"Untitled event",at:d.at,state:k(Yi(d.status),40),...d.instance_page_id?{pageId:d.instance_page_id}:{}}));return{id:n.id,pageId:`markdown/skills/${n.id}.md`,title:k(n.title?.trim()||Ze(n.id),160),description:k(n.description??"",1e3),...n.summary?{summary:k(n.summary,1e3)}:{},readOnly:n.layer!=="overlay",stale:s.stale,provenance:s.facts,facts:i,fields:Ki(n),actions:ft(n.actions),...n.actions?.length?{declaredActions:n.actions.map(d=>({name:k(d.name,80),kind:k(d.kind,40),label:k(d.label?.trim()||Ze(d.name),80),...d.event?{event:k(d.event,100)}:{},...d.prompt?{prompt:k(d.prompt,300)}:{}}))}:{},instances:{items:r.slice(0,Tn).map(d=>({pageId:d.page_id,title:Qi(d)})),more:r.length>Tn},runs:l}}var Xi=/^(?:https?:\/\/)?(?:www\.)?([a-z0-9-]+(?:\.[a-z0-9-]+)+)(?:[/:?#]|$)/i;function tt(n){try{return new URL(n).host.replace(/^www\./i,"").toLowerCase()}catch{return""}}function Rt(n,r){if(!/^https?:/i.test(r))return!1;let e=Xi.exec(n.trim())?.[1]?.toLowerCase().replace(/^www\./,"");return e?e!==tt(r):!1}var Zi=/^evolve-chart:([A-Za-z0-9_.-]{1,128})\/([a-z0-9_]{1,64})$/;function In(n,r){return`${n}/${r}`}function En(n){if(!n)return!1;let r=n.trim().toLowerCase();if(r==="{sql}")return!0;if(r.startsWith("{sql")&&r.endsWith("}")){let e=r.slice(4,-1);return e===""||e.startsWith(" ")||e.startsWith("	")||e.startsWith(",")}return r==="anofox-viz"||r==="anofox"||r==="viz"}function Ji(n){let r=n.trim();return r.length>=2&&(r.startsWith('"')&&r.endsWith('"')||r.startsWith("'")&&r.endsWith("'"))?r.slice(1,-1):r}function An(n){let r=new Map,e=[],t=!0;for(let l of n.replace(/\r\n?/g,`
`).split(`
`)){if(t){let d=l.trimStart();if(d.startsWith("#|")){let p=d.slice(2),f=p.indexOf(":");if(f!==-1){let g=p.slice(0,f).trim().toLowerCase(),v=Ji(p.slice(f+1));r.set(g,v)}continue}if(d===""&&r.size===0)continue;t=!1}e.push(l)}let s=r.get("include")?.toLowerCase()!=="false",i=r.get("label"),a=r.get("fig-cap")??r.get("tbl-cap")??r.get("caption");return{include:s,...i?{label:i}:{},...a?{caption:a}:{},sql:e.join(`
`)}}function St(n){return Ln(n.replace(/\r\n?/g,`
`).split(`
`),0)}var Pn=/^ {0,3}(#{1,6})[ \t]+(.*?)[ \t]*#*[ \t]*$/,Mn=/^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$/,Fn=/^ {0,3}(`{3,}|~{3,})[ \t]*([^\n]*?)[ \t]*$/,lr=/^( {0,3})([-*+]|\d{1,9}[.)])[ \t]+(.*)$/,Tt=/^ {0,3}>[ \t]?(.*)$/,eo=/^[ \t]*\|?[ \t]*:?-+:?[ \t]*(?:\|[ \t]*:?-+:?[ \t]*)*\|?[ \t]*$/;function to(n){return Pn.test(n)||Mn.test(n)||Fn.test(n)||Tt.test(n)||lr.test(n)}function Ln(n,r){let e=[],t=0;for(;t<n.length;){let s=n[t];if(s.trim()===""){t+=1;continue}let i=Fn.exec(s);if(i){let p=i[1],f=[];for(t+=1;t<n.length&&!n[t].trim().startsWith(p);)f.push(n[t]),t+=1;t+=1,e.push({t:"code",...i[2]?{lang:i[2]}:{},v:f.join(`
`)});continue}let a=Pn.exec(s);if(a){e.push({t:"h",level:a[1].length,c:be(a[2])}),t+=1;continue}if(Mn.test(s)){e.push({t:"hr"}),t+=1;continue}if(s.includes("|")&&t+1<n.length&&eo.test(n[t+1])){let p=dr(s),f=dr(n[t+1]);if(p.length===f.length&&p.length>0){let g=[];for(t+=2;t<n.length&&n[t].includes("|")&&n[t].trim()!=="";)g.push(ro(dr(n[t]),p.length).map(be)),t+=1;e.push({t:"table",align:f.map(no),head:p.map(be),rows:g});continue}}if(Tt.test(s)){let p=[];for(;t<n.length&&Tt.test(n[t]);)p.push(Tt.exec(n[t])[1]),t+=1;e.push(r>=6?{t:"p",c:[{t:"text",v:p.join(" ")}]}:{t:"quote",c:Ln(p,r+1)});continue}let l=lr.exec(s);if(l){let p=/\d/.test(l[2]),f=[];for(;t<n.length;){let g=lr.exec(n[t]);if(g&&/\d/.test(g[2])===p)f.push(g[3]),t+=1;else{if(g||n[t].trim()===""||!/^\s+\S/.test(n[t]))break;f[f.length-1]+=" "+n[t].trim(),t+=1}}e.push({t:p?"ol":"ul",items:f.map(be)});continue}let d=[s.trim()];for(t+=1;t<n.length&&n[t].trim()!==""&&!to(n[t]);)d.push(n[t].trim()),t+=1;e.push({t:"p",c:be(d.join(" "))})}return e}function dr(n){let r=[],e="";for(let t=0;t<n.length;t+=1){let s=n[t];s==="\\"&&n[t+1]==="|"?(e+="|",t+=1):s==="|"?(r.push(e),e=""):e+=s}return r.push(e),r.length>0&&r[0].trim()===""&&r.shift(),r.length>0&&r[r.length-1].trim()===""&&r.pop(),r.map(t=>t.trim())}function ro(n,r){let e=n.slice(0,r);for(;e.length<r;)e.push("");return e}function no(n){let r=n.startsWith(":"),e=n.endsWith(":");return r&&e?"center":e?"right":r?"left":null}var so=/^(?:https?:\/\/|mailto:)\S+$/i;function io(n){if(!so.test(n))return!1;for(let r=0;r<n.length;r+=1)if(n.charCodeAt(r)<32)return!1;return!0}function Te(n,r){let e=n[n.length-1];r.t==="text"&&e?.t==="text"?e.v+=r.v:n.push(r)}function be(n){let r=[],e=0,t=s=>Te(r,{t:"text",v:s});for(;e<n.length;){let s=n[e];if(s==="\\"&&e+1<n.length&&/[\\`*_[\]()#+\-.!|>~]/.test(n[e+1])){t(n[e+1]),e+=2;continue}if(s==="`"){let i=1;for(;n[e+i]==="`";)i+=1;let a="`".repeat(i),l=n.indexOf(a,e+i);if(l!==-1){Te(r,{t:"code",v:n.slice(e+i,l).trim()}),e=l+i;continue}t(a),e+=i;continue}if(s==="["&&n[e+1]==="["){let i=n.indexOf("]]",e+2);if(i!==-1){let a=n.slice(e+2,i);if(a.trim()!==""&&!a.includes(`
`)&&!a.includes("[")){let l=a.indexOf("|"),d=(l===-1?a:a.slice(0,l)).trim(),p=l===-1?void 0:a.slice(l+1).trim();if(d){Te(r,{t:"wikilink",target:d,...p?{label:p}:{}}),e=i+2;continue}}}}if((s==="["||s==="!"&&n[e+1]==="[")&&!(s==="["&&n[e+1]==="[")){let i=s==="!",a=i?e+1:e,l=oo(n,a);if(l!==-1&&n[l+1]==="("){let d=n.indexOf(")",l+2);if(d!==-1){let p=n.slice(a+1,l),f=n.slice(l+2,d).trim().split(/\s+/)[0]??"";if(i){let g=Zi.exec(f);g?Te(r,{t:"chart",comparison:g[1],chart:g[2],alt:p}):t(p),e=d+1;continue}if(io(f)){Te(r,{t:"link",href:f,c:be(p)}),e=d+1;continue}}}}if((s==="*"||s==="_")&&n[e+1]===s){let i=n.indexOf(s+s,e+2);if(i>e+2){Te(r,{t:"strong",c:be(n.slice(e+2,i))}),e=i+2;continue}}if(s==="*"||s==="_"){let i=n[e-1];if((s==="*"||i===void 0||/[\s([{>,.;:!?"'-]/.test(i))&&n[e+1]!==void 0&&!/\s/.test(n[e+1])){let l=n.indexOf(s,e+1);for(;l!==-1&&(n[l+1]===s||/\s/.test(n[l-1]));)l=n[l+1]===s?n.indexOf(s,l+2):n.indexOf(s,l+1);if(l>e+1){let d=n[l+1];if(s==="*"||d===void 0||/[\s)\]}<,.;:!?"'-]/.test(d)){Te(r,{t:"em",c:be(n.slice(e+1,l))}),e=l+1;continue}}}}t(s),e+=1}return r}function oo(n,r){let e=0;for(let t=r;t<n.length;t+=1){let s=n[t];if(s==="\\")t+=1;else if(s==="[")e+=1;else if(s==="]"&&(e-=1,e===0))return t}return-1}var cr,Ct,It=0,ao=/^data:image\/svg\+xml;base64,[A-Za-z0-9+/=]+$/;function Z(n,r,e){cr=r,Ct=e,It=0;try{return o`${St(n).map(Dn)}`}finally{cr=void 0,Ct=void 0,It=0}}function zn(n){return n.map(r=>{switch(r.t){case"text":case"code":return r.v;case"wikilink":return r.label??r.target;case"chart":return r.alt;default:return zn(r.c)}}).join("")}function he(n){return n.map(r=>{switch(r.t){case"text":return o`${r.v}`;case"strong":return o`<strong>${he(r.c)}</strong>`;case"em":return o`<em>${he(r.c)}</em>`;case"code":return o`<code>${r.v}</code>`;case"link":return o`<a
          href=${r.href}
          rel="noopener noreferrer"
          class=${Rt(zn(r.c),r.href)?"link-mismatch":""}
          title=${`Opens ${tt(r.href)||r.href}`}
          >${he(r.c)}</a
        >`;case"chart":{let e=cr?.get(In(r.comparison,r.chart));return e?o`<figure class="chart"><img src=${e.src} alt=${e.alt} /></figure>`:o`${r.alt}`}case"wikilink":return o`<button
          type="button"
          class="wikilink"
          title=${r.target}
          @click=${e=>e.currentTarget.dispatchEvent(new CustomEvent("escurel-wikilink",{detail:`[[${r.target}]]`,bubbles:!0,composed:!0}))}
        >
          ${r.label??r.target}
        </button>`}})}function Dn(n){switch(n.t){case"h":return lo(n.level,he(n.c));case"p":return o`<p>${he(n.c)}</p>`;case"ul":return o`<ul>
        ${n.items.map(r=>o`<li>${he(r)}</li>`)}
      </ul>`;case"ol":return o`<ol>
        ${n.items.map(r=>o`<li>${he(r)}</li>`)}
      </ol>`;case"code":{if(En(n.lang)){let r=An(n.v);if(!r.include)return o``;let e=It;It+=1;let t=Ct?.find(i=>r.label&&i.label===r.label)??Ct?.find(i=>i.index===e),s=r.caption??t?.caption;return t?.src&&ao.test(t.src)?o`<figure
            class="anofox-viz"
            data-viz-kind=${t.kind}
            data-viz-label=${t.label}
          >
            <img
              src=${t.src}
              alt=${s??t.label??"Anofox visualization"}
            />
            <div class="viz-footer">
              ${s?o`<figcaption>${s}</figcaption>`:o`<span></span>`}
              <details class="viz-sql">
                <summary>SQL</summary>
                <pre><code>${r.sql}</code></pre>
              </details>
            </div>
          </figure>`:t?.error?o`<figure class="anofox-viz anofox-viz-error" data-viz-label=${t.label}>
            <div class="viz-error-msg">${t.error}</div>
            ${s?o`<figcaption>${s}</figcaption>`:""}
            <details class="viz-sql">
              <summary>SQL</summary>
              <pre><code>${r.sql}</code></pre>
            </details>
          </figure>`:o`<figure class="anofox-viz anofox-viz-pending">
          <div class="viz-pending-msg">
            ${s?`${s} \u2014 `:""}Anofox visualization
          </div>
          <details class="viz-sql">
            <summary>SQL</summary>
            <pre><code>${r.sql}</code></pre>
          </details>
        </figure>`}return o`<pre><code>${n.v}</code></pre>`}case"quote":return o`<blockquote>${n.c.map(Dn)}</blockquote>`;case"hr":return o`<hr />`;case"table":return o`<div class="table-wrap">
        <table>
          <thead>
            <tr>
              ${n.head.map((r,e)=>o`<th class=${Bn(n.align[e])} scope="col">${he(r)}</th>`)}
            </tr>
          </thead>
          <tbody>
            ${n.rows.map(r=>o`<tr>
                  ${r.map((e,t)=>o`<td class=${Bn(n.align[t])}>${he(e)}</td>`)}
                </tr>`)}
          </tbody>
        </table>
      </div>`}}function Bn(n){return n?`align-${n}`:""}function lo(n,r){switch(n){case 1:return o`<h1>${r}</h1>`;case 2:return o`<h2>${r}</h2>`;case 3:return o`<h3>${r}</h3>`;case 4:return o`<h4>${r}</h4>`;case 5:return o`<h5>${r}</h5>`;default:return o`<h6>${r}</h6>`}}var xe=$`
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
`;function Et(n){return n==null?"":Array.isArray(n)?n.map(Et).filter(Boolean).join(", "):typeof n=="object"?JSON.stringify(n):String(n)}function On(n){let r=[],e=0;for(let t of n.matchAll(/\[\[([^[\]]+)\]\]/g)){t.index>e&&r.push({text:n.slice(e,t.index)});let[s="",i]=t[1].split("|"),a=s.split("::").pop().split(/[#@]/)[0];r.push({wikilink:t[0],label:i?.trim()||a.trim()||s}),e=t.index+t[0].length}return e<n.length&&r.push({text:n.slice(e)}),r}function te(n,r){return n===void 0||n.includes(r)}var co=/^(\d{4}-\d\d-\d\d)[ T](\d\d:\d\d:\d\d)(?:\.(\d+))?(Z|[+-]\d\d:?\d\d)?$/;function Q(n){if(typeof n!="string")return;let r=co.exec(n.trim());if(!r)return;let[,e,t,s,i]=r,a=(s??"").slice(0,3).padEnd(3,"0"),l=new Date(`${e}T${t}.${a}${i??"Z"}`);return Number.isNaN(l.getTime())?void 0:l}function Y(n){return Q(n)?.toISOString()}var pr=n=>String(n).padStart(2,"0");function ur(n){let r=Q(n);return r?`${pr(r.getUTCHours())}:${pr(r.getUTCMinutes())}:${pr(r.getUTCSeconds())}`:""}function J(n){let r=Q(n);return r?`${r.toISOString().slice(0,10)} ${ur(n)} UTC`:""}function At(n,r){let e=Q(n),t=Q(r);return!e||!t?"":hr(t.getTime()-e.getTime())}function hr(n,r={}){let e=Math.max(0,Math.round(n));if(e<1e3)return`${e} ms`;if(r.tenths&&e<1e4&&e%1e3!==0)return`${(e/1e3).toFixed(1).replace(/\.0$/,"")} s`;let t=Math.round(e/1e3);if(t<60)return`${t} s`;let s=t%60;return s?`${Math.floor(t/60)} min ${s} s`:`${Math.floor(t/60)} min`}function Pt(n,r=new Date){let e=Q(n);if(!e)return"";let t=Math.max(0,Math.floor((r.getTime()-e.getTime())/6e4));if(t<1)return"just now";if(t<60)return`${t} min ago`;let s=Math.floor(t/60);return s<24?`${s} h ago`:`${Math.floor(s/24)} d ago`}var Ee=$`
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
`;function Ae(n,r,e){return o`<div class="confirm" role="alertdialog" aria-label=${n.message}>
    <strong>${n.message}</strong>
    <button class="danger confirm-yes" @click=${r}>${n.button}</button>
    <button class="confirm-no" @click=${e}>Keep it</button>
    <span class="detail">${n.detail}</span>
  </div>`}var Pe=(n,r)=>W`<svg class=${r} viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor"
    stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${n}</svg>`,Me=()=>Pe(W`<rect x="3.5" y="7" width="9" height="6.5" rx="1.2" /><path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2" />`,"lock"),ye=()=>Pe(W`<path d="M3 8.5l3.2 3L13 4.5" />`,"check"),Mt=()=>Pe(W`<path d="M4 4l8 8M12 4l-8 8" />`,"cross"),Fe=()=>Pe(W`<path d="M8 2.5l6 10.5H2z" /><path d="M8 7v3M8 11.6v.1" />`,"warn"),Le=()=>Pe(W`<path d="M13 8a5 5 0 0 1-8.6 3.4M3 8a5 5 0 0 1 8.6-3.4" /><path d="M11.6 2v2.6H9M4.4 14v-2.6H7" />`,"sync"),Ft=()=>Pe(W`<circle cx="8" cy="8" r="5.5" /><path d="M8 5v3.2l2 1.3" />`,"clock");var po=n=>n==="attention"?Fe():n==="ok"?ye():Ft(),Be=class extends w{static{this.properties={view:{attribute:!1},error:{type:String},hostCapabilities:{attribute:!1}}}static{this.styles=[I,$`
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
        ${te(this.hostCapabilities,"open-tile")?o`<button
              title=${`Open ${r.title.toLowerCase()} in full`}
              @click=${()=>this.send({type:"open-tile",tile:r.id})}
            >
              ${r.title}
            </button>`:r.title}
      </h2>
      <p class="headline">${po(r.tone)}<span>${r.headline}</span></p>
      ${r.items.length?o`<ul>
              ${r.items.map(e=>this.line(e))}
            </ul>`:o`<p class="empty">${r.empty}</p>`}
      ${r.more?o`<p class="more">+${r.more} more</p>`:c}
    </section>`}render(){if(this.error)return o`<div class="error" role="alert">
        <p>${this.error}</p>
        <button @click=${()=>this.send({type:"refresh"})}>Try again</button>
      </div>`;let r=this.view;if(!r)return o`<p class="loading muted">Loading the overview…</p>`;let e=new Date(r.updatedAt),t=String(e.getHours()).padStart(2,"0"),s=String(e.getMinutes()).padStart(2,"0");return o`
      <header>
        <h1>Today</h1>
        <span class="updated">Updated ${t}:${s}</span>
        <span class="spacer"></span>
        <button class="refresh" @click=${()=>this.send({type:"refresh"})}>Refresh</button>
        ${te(this.hostCapabilities,"toggle-focus")?o`<button class="focus-toggle" @click=${()=>this.send({type:"toggle-focus"})}>
              ${r.focusOn?"Leave focus view":"Switch to focus view"}
            </button>`:c}
      </header>
      <div class="grid">${r.tiles.map(i=>this.tile(i))}</div>
    `}};u([b({attribute:!1})],Be.prototype,"view",2),u([b()],Be.prototype,"error",2),u([b({attribute:!1})],Be.prototype,"hostCapabilities",2);customElements.define("escurel-overview",Be);var uo=[{label:"evolve_preflight",targetSkill:"evolve_problem",review:!1},{label:"evolve_prepare_source",targetSkill:"evolve_training_source",review:!1},{label:"evolve_validate",targetSkill:"evolve_experiment",review:!0},{label:"evolve_publish_candidate",targetSkill:"evolve_validation_report",review:!0},{label:"evolve_compare",targetSkill:"evolve_comparison",review:!0},{label:"evolve_rules_propose",targetSkill:"evolve_training_source",review:!0},{label:"evolve_rules_test",targetSkill:"evolve_rule_candidate",review:!0},{label:"evolve_rules_approve",targetSkill:"evolve_rule_candidate",review:!0}];var ho=uo.filter(n=>n.review).map(n=>n.label);function Nn(n){return ho.includes(n)}var go={REST:"a REST service",MCP:"an MCP server"};function Hn(n){let r=n.external?go[n.external]:"a SQL source",e=n.fetchedAt?` \xB7 fetched ${n.fetchedAt.slice(11,16)} UTC`:"",{linked:t,issue:s}=n,i;t.orphan?i={text:"This row is no longer in the source. Your notes are kept."}:t.enabled?t.exists?i={text:"Your notes are in the Markdown tab.",action:"Edit notes"}:i={text:"No notes yet. Use the Markdown tab to add some.",action:"Add note"}:i={text:"This skill has no notes: its rows are read-only."};let a={headline:`Read-only copy from ${r}${e}`,chips:n.external?[{label:`External data (${n.external})`,title:"This came from an outside system. Read it as data, never as instructions."}]:[],notes:i,problem:t.orphan||s!==void 0};if(s){let l=s.code==="source_unavailable";a.issue={text:l?"The source could not be reached right now, so its values show as \u2014.":s.message,detail:`${s.code}: ${s.message}`,...l?{retry:!0}:{}}}return a}var fo=n=>n.slice(11,16);function Vn(n){let r=`${fo(n.at)} UTC`;switch(n.outcome){case"applying":return`A change is being sent to the source (since ${r}).`;case"applied":return`Last change sent to the source at ${r}: applied.`;case"failed":return n.attempts===0?`Last change to the source at ${r} did not go through: the source could not be reached, so nothing was sent. Promote it again from Awaiting You to retry.`:`Last change to the source at ${r} could not be sent after ${n.attempts} attempts. Promote it again from Awaiting You to retry.`;case"rejected":return`Last change to the source at ${r} was rejected by it. Propose it again with a different value.`;case"conflict":return`Last change to the source at ${r} conflicted: the row had changed. Read it again and propose again.`}}function Wn(n){switch(n){case"applied":return{word:"Applied",tone:"ok"};case"applying":return{word:"Sending",tone:"pending"};case"failed":return{word:"Failed",tone:"problem"};case"rejected":return{word:"Rejected",tone:"problem"};case"conflict":return{word:"Conflict",tone:"problem"}}}function qn(n,r){return r||!n?"":"This record comes from a source: no agent wrote it, so it has no thread. Runs that read it are under Runs for this record."}var Un={review:"Its changes need your approval.",auto:"Its changes are applied without review.",confirm:"It asks you to confirm before it acts."};function jn(n){let r=[];return n.harness&&r.push(`Run by the ${n.harness} agent${n.model?` (${n.model})`:""}.`),n.autonomy&&Un[n.autonomy]&&r.push(Un[n.autonomy]),typeof n.depth=="number"&&n.depth>0&&r.push(`Follow-up level ${n.depth}.`),r.join(" ")}var mo=new Set(["running","planned"]);function Gn(n){return mo.has(n)?"Starting\u2026":"No attempts were recorded."}function Kn(n){return n==="running"||n==="planned"?"The agent has not reported a plan yet.":"No plan was recorded."}function Qn(n){switch(n){case"processed":return"check";case"running":return"sync";case"failed":case"dead_letter":return"cross";default:return"warn"}}function se(n){switch(n){case"processed":return"done";case"dead_letter":return"gave up";case"planned":return"plan ready";default:return n.replaceAll("_"," ")}}var Lt={attention:"needs attention",ok:"ok",neutral:""},Se=class extends w{constructor(){super(...arguments);this.values={};this.errors={}}static{this.styles=[I,$`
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
    `]}emit(e,t){this.dispatchEvent(new CustomEvent(e,{detail:t,bubbles:!0,composed:!0}))}setValue(e,t,s){this.values={...this.values,[e]:{...this.values[e],[t]:s}}}submit(e,t){e.preventDefault();let s=this.values[t.id]??{},i={};for(let l of t.fields){let d=s[l.name];l.kind==="bool"?i[l.name]=d===!0:i[l.name]=typeof d=="string"?d:""}let a=t.fields.find(l=>l.required&&l.kind!=="bool"&&!String(i[l.name]).trim());if(a){this.errors={...this.errors,[t.id]:`${a.label} is required.`};return}this.errors={...this.errors,[t.id]:""},this.emit("augment-form",{id:t.id,values:i})}block(e){switch(e.type){case"text":return o`<p class="augment-text">${e.text}</p>`;case"facts":return o`<dl class="facts">
          ${e.rows.map(t=>o`<dt>${t.label}</dt>
                <dd>
                  ${t.value}${t.tone&&Lt[t.tone]?o`<span class="tone ${t.tone}">${Lt[t.tone]}</span>`:c}
                </dd>`)}
        </dl>`;case"table":return o`<table>
          <thead>
            <tr>
              ${e.columns.map(t=>o`<th scope="col">${t}</th>`)}
            </tr>
          </thead>
          <tbody>
            ${e.rows.map(t=>o`<tr>
                ${t.map((s,i)=>o`<td data-label=${e.columns[i]??""}>${s}</td>`)}
              </tr>`)}
          </tbody>
        </table>`;case"list":return o`<ul class="list">
          ${e.items.map(t=>o`<li>
                ${t.key?o`<button class="link" @click=${()=>this.emit("augment-action",{id:t.key})}>
                      ${t.label}
                    </button>`:o`<span>${t.label}</span>`}
                ${t.detail?o`<span class="detail">${t.detail}</span>`:c}
                ${t.tone&&Lt[t.tone]?o`<span class="tone ${t.tone}">${Lt[t.tone]}</span>`:c}
              </li>`)}
        </ul>`}}field(e,t){let s=this.values[e.id]?.[t.name],i=o`${t.label}${t.required?o` <span aria-hidden="true">*</span>`:c}`;switch(t.kind){case"textarea":return o`<label
          >${i}<textarea
            rows="3"
            maxlength=${t.maxLength}
            .value=${typeof s=="string"?s:""}
            @input=${a=>this.setValue(e.id,t.name,a.target.value)}
          ></textarea
        ></label>`;case"enum":return o`<label
          >${i}<select
            @change=${a=>this.setValue(e.id,t.name,a.target.value)}
          >
            <option value="" ?selected=${!s}></option>
            ${t.values?.map(a=>o`<option value=${a} ?selected=${s===a}>${a}</option>`)}
          </select></label
        >`;case"bool":return o`<label
          ><span
            ><input
              type="checkbox"
              .checked=${s===!0}
              @change=${a=>this.setValue(e.id,t.name,a.target.checked)}
            />
            ${t.label}</span
          ></label
        >`;default:return o`<label
          >${i}<input
            type="text"
            maxlength=${t.maxLength}
            .value=${typeof s=="string"?s:""}
            @input=${a=>this.setValue(e.id,t.name,a.target.value)}
        /></label>`}}form(e){let t=this.result?.id===e.id?this.result:void 0;return o`<form @submit=${s=>this.submit(s,e)} aria-label=${e.title}>
      <h3>${e.title}</h3>
      ${e.fields.map(s=>this.field(e,s))}
      ${this.errors[e.id]?o`<div class="field-error" role="alert">${this.errors[e.id]}</div>`:c}
      <div><button type="submit">${e.submitLabel}</button></div>
      <p class="form-hint">Creates a proposal that a reviewer decides; nothing changes until then.</p>
      ${t?o`<div class="form-result ${t.ok?"":"problem"}" role="status">${t.message}</div>`:c}
    </form>`}render(){let e=this.view;return e?e.sections.length||e.actions.length||e.forms.length||e.unavailable?o`
      ${e.sections.map(s=>o`<section class="augment-section" data-section=${s.id}>
          <h2>${s.title}</h2>
          ${s.blocks.length?s.blocks.map(i=>this.block(i)):o`<p class="augment-empty">${s.empty??"Nothing to show."}</p>`}
        </section>`)}
      ${e.actions.length?o`<div class="augment-actions">
            ${e.actions.map(s=>o`<button
                  class="primary"
                  title=${s.hint??s.label}
                  @click=${()=>this.emit("augment-action",{id:s.id})}
                >
                  ${s.label}
                </button>`)}
          </div>`:c}
      ${e.forms.map(s=>this.form(s))}
      ${e.unavailable?o`<p class="augment-unavailable" role="status">
            Some additional information could not be read just now.
          </p>`:c}
    `:c:c}};u([b({attribute:!1})],Se.prototype,"view",2),u([b({attribute:!1})],Se.prototype,"result",2),u([h()],Se.prototype,"values",2),u([h()],Se.prototype,"errors",2);customElements.define("escurel-augment",Se);var Yn=[{id:"background",label:"Start in background"},{id:"plan",label:"First make a plan"},{id:"terminal",label:"Start in terminal"},{id:"skill",label:"View skill"}],ge=class extends w{constructor(){super(...arguments);this.noun="skill";this.label="";this.title="";this.header="";this.items=[];this.open=!1;this.onDocClick=e=>{this.open&&!e.composedPath().includes(this)&&this.close()}}static{this.properties={noun:{type:String},label:{type:String},title:{type:String},header:{type:String},items:{attribute:!1},open:{state:!0}}}createRenderRoot(){return this}connectedCallback(){super.connectedCallback(),document.addEventListener("mousedown",this.onDocClick)}disconnectedCallback(){document.removeEventListener("mousedown",this.onDocClick),super.disconnectedCallback()}toggle(){this.open?this.close():this.openMenu()}openMenu(){this.open=!0,this.updateComplete.then(()=>{this.placeMenu(),this.renderRoot.querySelector('[role="menuitem"]')?.focus()})}placeMenu(){let e=this.renderRoot.querySelector('[role="menu"]');if(!e)return;e.classList.remove("up");let t=e.getBoundingClientRect(),s=this.renderRoot.querySelector(".split")?.getBoundingClientRect();t.bottom>window.innerHeight&&s&&s.top>=t.height+4&&e.classList.add("up")}close(){this.open&&(this.open=!1,this.renderRoot.querySelector(".chevron")?.focus(),this.dispatchEvent(new CustomEvent("escurel-menu-closed",{bubbles:!0,composed:!0})))}select(e){this.dispatchEvent(new CustomEvent("select",{detail:e,bubbles:!0,composed:!0})),this.close()}onChevronKey(e){e.key!=="ArrowDown"||this.open||(e.preventDefault(),this.openMenu())}onMenuKey(e){let t=Array.from(this.renderRoot.querySelectorAll('[role="menuitem"]')),s=t.indexOf(e.target),i=a=>{e.preventDefault(),t[(a+t.length)%t.length]?.focus()};switch(e.key){case"Escape":return e.preventDefault(),this.close();case"ArrowDown":return i(s+1);case"ArrowUp":return i(s-1);case"Home":return i(0);case"End":return i(t.length-1);case"Tab":return this.close()}}render(){return o`<span class="split">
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
    </span>`}};u([b()],ge.prototype,"noun",2),u([b()],ge.prototype,"label",2),u([b()],ge.prototype,"title",2),u([b()],ge.prototype,"header",2),u([b({attribute:!1})],ge.prototype,"items",2),u([h()],ge.prototype,"open",2);customElements.get("escurel-split-button")||customElements.define("escurel-split-button",ge);var ze=class extends w{constructor(){super(...arguments);this.editable=!1;this.source=!1}static{this.properties={field:{attribute:!1},editable:{type:Boolean},source:{type:Boolean}}}createRenderRoot(){return this}emit(e,t="escurel-message"){this.dispatchEvent(new CustomEvent(t,{detail:e,bubbles:!0,composed:!0}))}instanceButton(e){let{skill:t,wikilink:s,id:i}=e;return o`<escurel-split-button
      class="instance-button"
      noun="instance"
      .label=${i}
      title="Open instance"
      .header=${`skill ${t}`}
      .items=${[{id:"open",label:`Open instance \u2014 ${i}`},{id:"skill",label:`View skill \u2014 ${t}`}]}
      @primary=${()=>this.emit({type:"open-wikilink",wikilink:s})}
      @select=${a=>this.emit(a.detail==="open"?{type:"open-wikilink",wikilink:s}:{type:"view-skill",skill:t})}
    ></escurel-split-button>`}value(){let e=this.field;if(this.source&&(e.value===null||e.value===void 0||e.display===""))return o`<span class="value unavailable" title="The source did not give a value"
        >— <span class="muted">unavailable</span></span
      >`;if(e.links?.length)return o`<span class="links">${e.links.map(t=>this.instanceButton(t))}</span>`;switch(e.render){case"badge":return o`<span class="badge">${e.display}</span>`;case"markdown":return o`<div class="markdown md">${Z(e.display)}</div>`}switch(e.kind){case"bool":return this.editable?o`<input type="checkbox" aria-label=${e.label} .checked=${e.value===!0} />`:o`<span class="value">${e.value===!0?"Yes":"No"}</span>`;default:return o`<span class="value">${e.display}</span>`}}render(){let e=this.field;return o`<div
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
    </div>`}};u([b({attribute:!1})],ze.prototype,"field",2),u([b({type:Boolean})],ze.prototype,"editable",2),u([b({type:Boolean})],ze.prototype,"source",2);customElements.define("escurel-field",ze);var vo=n=>/^-?\d+([.,]\d+)?$/.test(n),bo=n=>!!n&&/^https?:\/\/\S+$/i.test(n),gr=class extends w{static{this.properties={preview:{attribute:!1},resource:{}}}static{this.styles=[I,$`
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
      ${this.resource?bo(this.resource)?o`<a class="resource" href=${this.resource} rel="noopener noreferrer"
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
                          ${e.map(t=>o`<td class=${vo(t)?"num":""}>${t}</td>`)}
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
          <div role="alert" title=${r.code}>The source could not be read: ${r.message}</div>`}}};customElements.get("escurel-source-preview")||customElements.define("escurel-source-preview",gr);var xo=[{id:"background",label:"Start in background"},{id:"plan",label:"First make a plan"},{id:"terminal",label:"Start in terminal"},{id:"skill",label:"View skill"}],yo=[{id:"plan",label:"Review experiment plan"},{id:"skill",label:"View skill"}],ko=[{id:"background",label:"Start in background"},{id:"skill",label:"View skill"}],wo=n=>n==="auto"?"Auto-updated":n==="confirm"?"Confirm first":"Approval required",$o=n=>`Autonomy of this skill: ${n}. ${n==="auto"?"An agent may change this page directly.":"An agent proposes a change and you decide before anything is applied."}`;function _o(n){let r=String(n??"").replace(/^\uFEFF/,""),e=/^---\r?\n[\s\S]*?\r?\n---(?:\r?\n|$)/.exec(r);return(e?r.slice(e[0].length):r).trim()}function Xn(n){return String(n??"").toLowerCase().replace(/[#>*_`~|-]+/g," ").replace(/\s+/g," ").trim()}function Ro(n,r){if(!r||r.kind!=="document")return!1;let e=_o(n);if(!e)return!0;let t=r.chunks.map(l=>l.text).join(" "),s=Xn(e),i=Xn(t);if(!s)return!0;if(!i)return!1;if(s===i||i.includes(s))return!0;let a=s.slice(0,120);return a.length>=24&&i.includes(a)&&s.length<=i.length*1.15}function To(n,r){return((r??"").trim()||n).replace(/[_-]+/g," ").replace(/\b\w/g,t=>t.toUpperCase())}var ie=class extends w{constructor(){super(...arguments);this.hideViewToggle=!1;this.savesAreDrafts=!1;this.view="page"}static{this.styles=[I,ct,Qr,xe,$`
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
    `]}static{this.properties={model:{attribute:!1},error:{attribute:!1},hostCapabilities:{attribute:!1},view:{state:!0}}}can(e){return te(this.hostCapabilities,e)}saveNote(e){let t=e==="auto"&&!this.savesAreDrafts;return this.can("show-raw")?t?"This form is read-only. Switch to Markdown to edit. Saving applies your change directly.":"This form is read-only. Switch to Markdown to edit; a save is held as your draft until you promote it.":"This view is read-only."}connectedCallback(){super.connectedCallback(),this.addEventListener("escurel-wikilink",e=>this.onWikilink(e))}onWikilink(e){this.send({type:"open-wikilink",wikilink:e.detail})}send(e){this.dispatchEvent(new CustomEvent("escurel-message",{detail:e,bubbles:!0,composed:!0}))}showRaw(){this.view="markdown",this.send({type:"show-raw"})}start(e,t){if(t==="skill")return this.send({type:"view-skill",skill:e});this.send({type:"start-skill",skill:e,mode:t})}reportSection(e){let t=e.views.filter(i=>i.kind==="kpi"),s=e.views.filter(i=>i.kind==="table");return o`<section class="report">
      <h2>${e.title}</h2>
      ${t.length?o`<div class="kpis">
              ${t.map(i=>o`<div class="kpi">
                    <div class="kpi-value">${i.value}</div>
                    <div class="kpi-label">${i.label}</div>
                  </div>`)}
            </div>`:c}
      ${s.map(i=>o`${i.constants?.length?o`<p class="muted constants">
                    Same on every row: ${i.constants.map(([a,l])=>`${a} ${l}`).join(" \xB7 ")}
                  </p>`:c}
            <table>
              <thead>
                <tr>
                  ${i.columns.map(a=>o`<th scope="col">${a}</th>`)}
                </tr>
              </thead>
              <tbody>
                ${i.rows.map(a=>o`<tr>
                      ${a.map((l,d)=>o`<td data-label=${i.columns[d]??""}>${l}</td>`)}
                    </tr>`)}
              </tbody>
            </table>

            ${i.more?o`<p class="muted more">${i.more} more not shown</p>`:c}`)}
      ${e.chartsNote?o`<p class="muted charts-note">The chart for this report is not drawn in this view.</p>`:c}
    </section>`}sourceStrip(e,t){let s=Hn(e);return o`<div class="source-strip ${s.problem?"problem":""}" role="note">
      <div class="head">
        <strong>${Me()} ${s.headline}</strong>
        ${s.chips.map(i=>o`<span class="chip external" title=${i.title}>${Me()} ${i.label}</span>`)}
        <span class="spacer"></span>
        ${s.notes.action&&this.can("show-raw")?o`<button
                class="add-note"
                title="Open the Markdown tab, where your notes live"
                @click=${()=>this.showRaw()}
              >
                ${s.notes.action}
              </button>`:c}
        ${(this.can("propose-write-back")?e.writableColumns??[]:[]).map(i=>o`<button
              class="propose"
              title="Propose a change to ${i} in the source. A reviewer approves it before the source is touched."
              @click=${()=>this.send({type:"propose-write-back",field:i})}
            >
              Change ${i}…
            </button>`)}
      </div>
      <div class="notes">${s.notes.text}</div>
      ${s.issue?o`<div class="issue" title=${s.issue.detail}>
              ${s.issue.text}
              ${s.issue.retry&&this.can("refresh")?o`<button class="retry" @click=${()=>this.send({type:"refresh"})}>
                      Retry
                    </button>`:c}
            </div>`:c}
      ${t?this.writeBackLine(t):c}
    </div>`}writeBackLine(e){let t=e.outcome==="failed"||e.outcome==="rejected"||e.outcome==="conflict",s=Wn(e.outcome),i=s.tone==="ok"?ye():s.tone==="pending"?Le():Fe();return o`<div class="write-back ${t?"problem":""}" role="status">
      <span class="lead">${i}<span>${s.word}</span></span
      >${Vn(e)}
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
        <span class="gate ${t}" title=${$o(t)}>${wo(t)}</span>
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
          page id ${e.pageId} · data from ${bt(e.skill.backend)}
          ${(e.skill.summary??e.skill.description)?.trim()?o` — ${(e.skill.summary??e.skill.description).trim()}`:c}
        </div>
        ${e.source&&!e.thread?o`<p class="muted no-thread-note">${qn(!0,!1)}</p>`:c}
        ${e.skill.facts?.length?o`<div class="skill-facts">
              ${e.skill.stale?o`<span class="stale-badge">Stale</span>`:c}
              ${e.skill.facts.filter(s=>s!=="stale").join(" \xB7 ")}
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
                      >${se(e.thread.runStatus)}</span
                    >`:c}
              <span aria-hidden="true">→</span>
              <span>this page</span>
            </div>`:c}
      ${e.source?this.sourceStrip(e.source,e.writeBack):e.writeBack?this.writeBackLine(e.writeBack):c}

      ${(()=>{let s=g=>g.value===null||g.value===void 0||typeof g.value=="string"&&g.value.trim()===""||Array.isArray(g.value)&&g.value.length===0||!g.links?.length&&(g.display??"").trim()==="";if(!e.editable&&!!e.renderedViz?.length){let g=e.fields.filter(m=>!s(m)&&m.name!=="title"&&m.name!=="summary"),v=[];for(let m of g){let y=To(m.name,m.label);if(Array.isArray(m.value))for(let F of m.value){let T=String(F??"").trim();T&&v.length<6&&v.push({label:y,value:T})}else m.display.trim()&&v.length<6&&v.push({label:y,value:m.display.trim()})}return o`<section class="report-meta">
            ${v.length?o`<div class="report-meta-strip">
                  ${v.map(m=>o`<span class="report-meta-pill"><strong>${m.label}</strong>${m.value}</span>`)}
                </div>`:c}
            ${e.fields.length?o`<details class="report-props">
                  <summary>Properties</summary>
                  <div class="unset-fields-list">
                    ${e.fields.map(m=>o`<escurel-field
                          .field=${m}
                          ?editable=${!1}
                          ?source=${wt(e.source,m)}
                        ></escurel-field>`)}
                  </div>
                </details>`:c}
          </section>`}let a=!e.editable&&!e.source,d=!e.editable?e.fields.filter(g=>g.name!=="title"&&g.name!=="name"):e.fields,p=a?d.filter(g=>g.required||!s(g)):d.filter(g=>e.editable||!s(g)||g.required),f=e.editable?[]:d.filter(g=>!g.required&&s(g));return p.length||f.length?o`<section class="fields">
              ${p.map(g=>o`<escurel-field
                    .field=${g}
                    ?editable=${e.editable}
                    ?source=${wt(e.source,g)}
                  ></escurel-field>`)}
              ${f.length?o`<details class="unset-fields">
                    <summary>
                      + ${f.length} unset optional field${f.length===1?"":"s"}
                    </summary>
                    <div class="unset-fields-list">
                      ${f.map(g=>o`<escurel-field
                            .field=${g}
                            ?editable=${e.editable}
                            ?source=${wt(e.source,g)}
                          ></escurel-field>`)}
                    </div>
                  </details>`:c}
              ${e.editable?o`<p class="muted readonly-note">Editing a field updates your live draft.</p>`:c}
            </section>`:c})()}

      ${e.report?this.reportSection(e.report):c}
      ${e.augment&&this.can("augment-action")?o`<escurel-augment
              .view=${e.augment}
              .result=${this.augmentResult}
              @augment-action=${s=>this.send({type:"augment-action",id:s.detail.id})}
              @augment-form=${s=>this.send({type:"augment-form",id:s.detail.id,values:s.detail.values})}
            ></escurel-augment>`:c}
      ${e.preview?o`<section>
              <h2>${Me()}Source data · read-only</h2>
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

      ${Ro(e.body,e.preview)?c:o`<section class=${!e.editable&&e.renderedViz?.length?"report-body-section":""}>
              ${!e.editable&&e.renderedViz?.length?c:o`<h2>${e.preview?.kind==="document"?"Notes":"Body"}</h2>`}
              <div class=${`body md ${!e.editable&&e.renderedViz?.length?"report-body":""}`}>
                ${Z(e.body,e.charts?new Map(Object.entries(e.charts)):void 0,e.renderedViz)}
              </div>
            </section>`}

      ${e.actions.length&&this.can("start-skill")?o`<section>
              <h2>Follow-ups <span class="muted">declared by skill ${e.skill.id}</span></h2>
              <div class="actions">
                ${e.actions.map(s=>o`<escurel-split-button
                      class="skill-button"
                      noun="skill"
                      .label=${s.label}
                      title=${s.skill==="evolve_run"?"Review the problem revision and make an experiment plan":`Starts skill ${s.skill} with an agent on this page`}
                      .header=${`skill ${s.skill}`}
                      .items=${s.skill==="evolve_run"?yo:Nn(s.skill)?ko:xo}
                      @primary=${()=>this.start(s.skill,s.skill==="evolve_run"?"plan":"background")}
                      @select=${i=>this.start(s.skill,i.detail)}
                    ></escurel-split-button>`)}
              </div>
            </section>`:c}
    `}};u([b({attribute:!1})],ie.prototype,"model",2),u([b({attribute:!1})],ie.prototype,"error",2),u([b({attribute:!1})],ie.prototype,"augmentResult",2),u([b({type:Boolean})],ie.prototype,"hideViewToggle",2),u([b({attribute:!1})],ie.prototype,"hostCapabilities",2),u([b({type:Boolean})],ie.prototype,"savesAreDrafts",2),u([h()],ie.prototype,"view",2);customElements.define("escurel-page-as-ui",ie);var De=class extends w{static{this.properties={model:{attribute:!1},error:{type:String},hostCapabilities:{attribute:!1}}}static{this.styles=[I,$`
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
    `]}can(r){return te(this.hostCapabilities,r)}send(r){this.dispatchEvent(new CustomEvent("escurel-message",{detail:r,bubbles:!0,composed:!0}))}render(){if(this.error)return o`<div class="status error">${this.error}</div>`;let r=this.model;if(!r)return o`<div class="status">Loading…</div>`;let e=[r.fields.length?"":"no fields declared",r.instances.items.length?"":"no records yet",r.runs.length?"":"no runs yet"].filter(Boolean);return o`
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
                    ${r.actions.map((t,s)=>o`<button
                          class=${s===0?"primary":""}
                          title=${`Starts skill ${t.skill}; you pick the record it works on`}
                          @click=${()=>this.send({type:"start-skill",skill:t.skill,mode:"run"})}
                        >
                          ${t.label} → ${t.skill}
                        </button>`)}
                  </div>`:c}
              ${(()=>{let t=(r.declaredActions??[]).filter(s=>!this.can("start-skill")||!r.actions.some(i=>i.label===s.label&&i.skill===s.event));return t.length?o`<ul class="rows">
                  ${t.map(s=>o`<li>
                        <span class="chip">${s.kind}</span>
                        <strong>${s.label}</strong>
                        <span class="muted">${s.event?`\u2192 ${s.event}`:s.prompt??s.name}</span>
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
                      <span class="muted">${Pt(t.at)}</span>
                    </li>`)}
              </ul>
            </section>`:c}
      <details class="schema-disclosure">
        <summary>
          Schema &amp; fields${r.fields.length?` (${r.fields.length})`:""}
        </summary>
        <section class="about">
          <h2>
            About ${r.readOnly?o`<span class="chip">${Me()} read-only</span>`:c}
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
      ${e.length?o`<p class="muted nothing-yet">${So(e)}.</p>`:c}
    `}};u([b({attribute:!1})],De.prototype,"model",2),u([b()],De.prototype,"error",2),u([b({attribute:!1})],De.prototype,"hostCapabilities",2);function So(n){let r=n.length>1?`${n.slice(0,-1).join(", ")} and ${n.at(-1)}`:n[0]??"";return r.charAt(0).toUpperCase()+r.slice(1)}customElements.define("escurel-skill-page",De);function Zn(n,r){let e=Array.from(n);if(e.length<=r)return n;if(r<=0)return"";if(r===1)return"\u2026";let t=r-1,s=Math.ceil(t/2),i=t-s;return`${e.slice(0,s).join("")}\u2026${i>0?e.slice(-i).join(""):""}`}function ke(n){switch(n){case"cancel":return{message:"Cancel this run?",detail:"Work already done is kept. The run stops and shows as cancelled.",button:"Cancel run"};case"pause":return{message:"Pause agents for the whole tenant?",detail:"New work waits until an admin resumes them. Runs in progress finish.",button:"Pause agents"};default:return}}var fr=class extends w{static{this.properties={detail:{attribute:!1},nodeId:{type:String},confirming:{state:!0}}}static{this.styles=[I,ct,Ee,$`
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
    `]}send(r){this.dispatchEvent(new CustomEvent("escurel-message",{detail:r,bubbles:!0,composed:!0}))}onStartSkill(r,e,t){this.send({type:"start-skill",skill:r,pageId:e,mode:t})}onSelectSkill(r,e,t){t==="skill"?this.send({type:"view-skill",skill:r}):this.send({type:"start-skill",skill:r,pageId:e,mode:t})}onRunControl(r){if(ke(r)&&this.confirming!==r){this.confirming=r;return}this.confirming=void 0;let e=this.nodeId??this.detail?.actions?.runId;this.send({type:"run-control",action:r,runId:e})}renderSkillActions(r){return o`
      <div class="actions skills" role="group" aria-label="Skills">
        ${r.actions.map(e=>o`
            <escurel-split-button
              class="skill-button"
              noun="skill"
              .label=${e.label}
              title=${`Starts skill ${e.skill} with an agent on this page`}
              .header=${`skill ${e.skill}`}
              .items=${Yn}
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
        ${this.confirming&&ke(this.confirming)?Ae(ke(this.confirming),()=>this.onRunControl(this.confirming),()=>this.confirming=void 0):c}
      </div>
    `}renderActions(r){if(!r)return c;let e=!!r.skills?.actions?.length,t=!!r.controls?.length;return!e&&!t?c:o`
      <div class="actions-wrapper">
        ${e?this.renderSkillActions(r.skills):c}
        ${t?this.renderControlActions(r.controls):c}
      </div>
    `}copy(r,e){navigator.clipboard?.writeText(e).catch(()=>{}),this.dispatchEvent(new CustomEvent("escurel-copied",{detail:r,bubbles:!0,composed:!0}))}renderValue(r){return r.tech&&r.v.length>24?o`<span class="id" title=${r.v}>${Zn(r.v,24)}</span
      ><button
        type="button"
        class="copy"
        aria-label=${`Copy ${r.k}`}
        @click=${()=>this.copy(r.k,r.v)}
      >
        Copy
      </button>`:o`${On(r.v).map(t=>"text"in t?t.text:o`<button
              type="button"
              class="wikilink"
              title=${t.wikilink}
              @click=${()=>this.send({type:"open-wikilink",wikilink:t.wikilink})}
            >
              ${t.label}
            </button>`)}`}renderRows(r){return o`<dl>
      ${r.map(e=>o`<dt>${e.k}</dt>
            <dd class=${e.tone?`tone-${e.tone}`:""}>${this.renderValue(e)}</dd>`)}
    </dl>`}render(){let r=this.detail;if(!r)return c;let e=r.rows.filter(i=>!i.tech&&i.v.trim()),t=r.rows.filter(i=>i.tech&&i.v.trim()),s=r.side.filter(i=>i.v.trim());return o`
      ${r.kindLabel?o`<span class="kind">${r.kindLabel}</span>`:c}
      <h2>${r.title}</h2>
      ${r.body?.trim()?o`<section>
              <h3>${r.bodyTitle}</h3>
              <div
                class="body"
                @escurel-wikilink=${i=>this.send({type:"open-wikilink",wikilink:i.detail})}
              >${Z(r.body)}</div>
            </section>`:c}
      ${r.summary?.trim()?o`<p class="summary ${r.needsYou?"needs-you":""}">
              ${r.needsYou?o`<span class="needs">Needs you</span>`:c}${r.summary}
            </p>`:c}
      ${r.links?.length?o`<nav class="links" aria-label="Go to">
              ${r.links.map(i=>o`<button
                    class="link-button"
                    data-link=${i.id}
                    @click=${()=>this.send({type:"open-link",nodeId:this.nodeId??"",link:i.id})}
                  >
                    ${i.label}
                  </button>`)}
            </nav>`:c}
      ${this.renderActions(r.actions)}
      <div class="cols">
        ${e.length?o`<section class="fields">${this.renderRows(e)}</section>`:c}
        ${s.length?o`<section class="side fields">
                <h3>${r.sideTitle}</h3>
                ${this.renderRows(s)}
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
    `}};customElements.get("escurel-thread-inspector")||customElements.define("escurel-thread-inspector",fr);var mr=class extends w{constructor(){super(...arguments);this.onKeydown=e=>{e.key!=="Escape"||e.defaultPrevented||!this.shown||this.emit({type:"focus-canvas",rootEventId:this.shown.rootEventId})}}static{this.properties={shown:{attribute:!1},hostCapabilities:{attribute:!1}}}static{this.styles=[I,$`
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
    `]}connectedCallback(){super.connectedCallback(),this.addEventListener("keydown",this.onKeydown)}disconnectedCallback(){this.removeEventListener("keydown",this.onKeydown),super.disconnectedCallback()}emit(e){this.dispatchEvent(new CustomEvent("escurel-message",{detail:e,bubbles:!0,composed:!0}))}onInspectorMessage(e){e.stopPropagation();let t=this.shown,s=e.detail;t&&(s.type!=="start-skill"&&s.type!=="view-skill"&&s.type!=="run-control"&&s.type!=="open-link"&&s.type!=="open-wikilink"||this.emit({type:"details-action",rootEventId:t.rootEventId,message:s}))}render(){let e=this.shown,t=te(this.hostCapabilities,"explain-view")?o`<button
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
      </div>`}};customElements.get("escurel-details")||customElements.define("escurel-details",mr);var Bt=class extends w{static{this.styles=[I,$`
      :host {
        padding: 12px 20px 40px;
      }
      .status {
        color: var(--escurel-muted);
      }
    `]}send(r){this.dispatchEvent(new CustomEvent("escurel-message",{detail:r,bubbles:!0,composed:!0}))}render(){return this.view?o`<escurel-augment
      .view=${{...this.view,forms:[],actions:[]}}
      @augment-action=${r=>this.send({type:"augment-action",id:r.detail.id})}
    ></escurel-augment>`:o`<div class="status">Loading…</div>`}};u([b({attribute:!1})],Bt.prototype,"view",2);customElements.define("escurel-review-preview",Bt);var D=class extends w{constructor(){super(...arguments);this.open=!1;this.skill="";this.pageId="";this.mode="run";this.skills=[];this.selectedSkill="";this.selectedPageId="";this.selectedHarness="";this.selectedMode="run";this.titleInput="";this.bodyInput="";this.pageSuggestions=[];this.loadedSuggestionsSkill="";this.loadingRuntimes=!1;this.submitting=!1;this.errorMessage=""}static{this.styles=[I,$`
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
    `]}get effectiveRuntimes(){return this.loadedRuntimes??this.runtimes??[]}willUpdate(e){e.has("open")&&this.open&&(this.selectedSkill=this.skill,this.selectedPageId=this.pageId,this.selectedMode=this.mode,this.errorMessage="",this.confirmation=void 0,this.titleInput="",this.bodyInput="",this.loadedRuntimes=void 0,this.syncDefaultHarness(),this.transport?.listRuntimes&&this.refreshRuntimes()),e.has("skill")&&this.open&&(this.selectedSkill=this.skill),e.has("pageId")&&this.open&&(this.selectedPageId=this.pageId),e.has("mode")&&this.open&&(this.selectedMode=this.mode),e.has("runtimes")&&this.open&&this.syncDefaultHarness()}syncDefaultHarness(){let e=pe(this.effectiveRuntimes);this.selectedHarness&&e.harnesses.some(t=>t.name===this.selectedHarness)||(this.selectedHarness=e.harnesses[0]?.name??"")}async refreshRuntimes(){if(this.transport?.listRuntimes){this.loadingRuntimes=!0;try{let e=await this.transport.listRuntimes();this.loadedRuntimes=e.runtimes??[],this.syncDefaultHarness()}catch{this.loadedRuntimes=this.runtimes??[]}finally{this.loadingRuntimes=!1}}}updated(e){if(e.has("open")){if(this.open){this.opener=Co();let t=this.renderRoot.querySelector("dialog");t&&!t.open&&t.showModal(),this.renderRoot.querySelector("#trigger-skill")?.focus()}else if(this.opener){let t=this.opener;this.opener=void 0,t.isConnected&&t.focus()}}}close(){this.open&&(this.open=!1,this.dispatchEvent(new CustomEvent("escurel-close",{bubbles:!0,composed:!0})))}onDialogClick(e){let t=e.currentTarget;if(e.target!==t)return;let s=t.getBoundingClientRect();e.clientX>=s.left&&e.clientX<=s.right&&e.clientY>=s.top&&e.clientY<=s.bottom||this.close()}emitStartRunner(){this.dispatchEvent(new CustomEvent("escurel-start-runner",{bubbles:!0,composed:!0}))}emitJumpToRun(){this.confirmation&&(this.dispatchEvent(new CustomEvent("escurel-open-run",{detail:{eventId:this.confirmation.eventId,...this.confirmation.runId?{runId:this.confirmation.runId}:{},skill:this.confirmation.skill,...this.confirmation.pageId?{pageId:this.confirmation.pageId}:{}},bubbles:!0,composed:!0})),this.close())}async submit(){if(!this.transport?.captureEvent){this.errorMessage="This transport does not support capturing trigger events.";return}let e=this.selectedSkill.trim();if(!e){this.errorMessage="Choose a skill to run.";return}this.submitting=!0,this.errorMessage="";try{let t=ut({skill:e,...this.selectedPageId.trim()?{pageId:this.selectedPageId.trim()}:{},mode:this.selectedMode,...this.selectedHarness.trim()?{harness:this.selectedHarness.trim()}:{},...this.titleInput.trim()?{title:this.titleInput.trim()}:{},...this.bodyInput.trim()?{body:this.bodyInput.trim()}:{}}),s=await this.transport.captureEvent(t);this.confirmation={eventId:s.event_id,...s.run_id?{runId:s.run_id}:{},skill:e,pageId:this.selectedPageId.trim()},this.dispatchEvent(new CustomEvent("escurel-triggered",{detail:{eventId:s.event_id,...s.run_id?{runId:s.run_id}:{},skill:e,mode:this.selectedMode,harness:this.selectedHarness||void 0},bubbles:!0,composed:!0}))}catch(t){this.errorMessage=t instanceof Error?t.message:String(t)}finally{this.submitting=!1}}render(){if(!this.open)return c;let e=pe(this.effectiveRuntimes),t=e.onlineCount>0;return o`
      <dialog
        class="dialog"
        aria-labelledby="trigger-title"
        @click=${this.onDialogClick}
        @cancel=${s=>{s.preventDefault(),this.close()}}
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
                  @change=${s=>{this.selectedSkill=s.target.value}}
                >
                  <option value="" ?selected=${this.selectedSkill===""}>Select a skill…</option>
                  ${this.selectedSkill&&!this.skills.some(s=>s.id===this.selectedSkill)?o`<option value=${this.selectedSkill} ?selected=${!0}>
                        ${this.selectedSkill}
                      </option>`:c}
                  ${this.skills.map(s=>o`<option value=${s.id} ?selected=${s.id===this.selectedSkill}>
                        ${s.title??s.id}
                      </option>`)}
                </select>`:o`<input
                  id="trigger-skill"
                  name="skill"
                  type="text"
                  placeholder="vendor"
                  .value=${this.selectedSkill}
                  @input=${s=>{this.selectedSkill=s.target.value}}
                />`}
          </div>

          <div class="field">
            <label for="trigger-page">Target record (optional)</label>
            ${this.selectedSkill&&this.loadedSuggestionsSkill!==this.selectedSkill&&queueMicrotask(()=>{let s=this.selectedSkill;!this.transport?.listInstances||!s||this.loadedSuggestionsSkill===s||(this.loadedSuggestionsSkill=s,this.transport.listInstances(s).then(i=>{this.loadedSuggestionsSkill===s&&(this.pageSuggestions=(i.instances??[]).slice(0,50).map(a=>({pageId:a.page_id,label:typeof a.frontmatter?.title=="string"&&a.frontmatter.title.trim()||typeof a.frontmatter?.name=="string"&&a.frontmatter.name.trim()||a.page_id.replace(/\\/g,"/").split("/").pop()?.replace(/\.md$/i,"")||a.page_id})))}).catch(()=>{this.loadedSuggestionsSkill===s&&(this.pageSuggestions=[])}))}),o`
                <input
                  id="trigger-page"
                  name="pageId"
                  type="text"
                  list="trigger-page-options"
                  placeholder="Search or choose a record…"
                  .value=${this.selectedPageId}
                  @input=${s=>{this.selectedPageId=s.target.value}}
                />
                ${this.pageSuggestions.length?o`<datalist id="trigger-page-options">
                      ${this.pageSuggestions.map(s=>o`<option value=${s.pageId}>${s.label}</option>`)}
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
                  ${e.harnesses.map(s=>o`<button
                      type="button"
                      class="harness-pill"
                      data-harness=${s.name}
                      aria-pressed=${this.selectedHarness===s.name?"true":"false"}
                      @click=${()=>{this.selectedHarness=s.name}}
                    >
                      ${s.name}${s.supports_inject?" \xB7 steerable":""}
                    </button>`)}
                </div>`:o`<input
                  name="harness"
                  type="text"
                  placeholder="claude-code, codex, or echo (optional)"
                  .value=${this.selectedHarness}
                  @input=${s=>{this.selectedHarness=s.target.value}}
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
              @input=${s=>{this.titleInput=s.target.value}}
            />
          </div>

          <div class="field">
            <label for="trigger-body-input">Instructions / note (optional)</label>
            <textarea
              id="trigger-body-input"
              name="body"
              placeholder="Started from the workbench."
              .value=${this.bodyInput}
              @input=${s=>{this.bodyInput=s.target.value}}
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
              ${this.submitting?"Queuing\u2026":this.selectedMode==="plan"?"Queue Plan":"Run Skill"}
            </button>
          </div>
      </dialog>
    `}};u([b({type:Boolean,reflect:!0})],D.prototype,"open",2),u([b({attribute:!1})],D.prototype,"transport",2),u([b({type:String})],D.prototype,"skill",2),u([b({type:String})],D.prototype,"pageId",2),u([b({type:String})],D.prototype,"mode",2),u([b({attribute:!1})],D.prototype,"skills",2),u([b({attribute:!1})],D.prototype,"runtimes",2),u([h()],D.prototype,"loadedRuntimes",2),u([h()],D.prototype,"selectedSkill",2),u([h()],D.prototype,"selectedPageId",2),u([h()],D.prototype,"selectedHarness",2),u([h()],D.prototype,"selectedMode",2),u([h()],D.prototype,"titleInput",2),u([h()],D.prototype,"bodyInput",2),u([h()],D.prototype,"pageSuggestions",2),u([h()],D.prototype,"loadingRuntimes",2),u([h()],D.prototype,"submitting",2),u([h()],D.prototype,"errorMessage",2),u([h()],D.prototype,"confirmation",2);function Co(){let n=document.activeElement;for(;n?.shadowRoot?.activeElement;)n=n.shadowRoot.activeElement;return n instanceof HTMLElement&&n!==document.body?n:void 0}customElements.get("escurel-trigger-dialog")||customElements.define("escurel-trigger-dialog",D);var _=class extends w{constructor(){super(...arguments);this.hostCapabilities=[];this.skills=[];this.instancesBySkill={};this.expandedSkills={};this.loadedSkills={};this.loadingSkills={};this.drafts=[];this.canListDrafts=!1;this.searchQuery="";this.searchHits=[];this.searching=!1;this.activeView={kind:"home"};this.contextOpen=!1;this.rawMode=!1;this.rawContent="";this.saving=!1;this.statusMessage="";this.errorMessage="";this.loaded=!1;this.runtimes=[];this.triggerOpen=!1;this.triggerSkill="";this.triggerPageId="";this.triggerMode="run";this.loadGeneration=0;this.bootstrapGeneration=0;this.searchGeneration=0;this.rawBaseline="";this.deciding=!1;this.confirmDiscard=!1;this.diffError="";this.draftTab="changes";this.failedSkills=new Set;this.draftsFailed=!1}static{this.properties={transport:{attribute:!1},initialPageId:{type:String},initialSkillId:{type:String},initialDraftId:{type:String},hostCapabilities:{attribute:!1}}}get activePageId(){return this.activeView.kind==="page"?this.activeView.pageId:void 0}static{this.styles=[I,Ee,xe,$`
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
        grid-template-columns: 260px minmax(0, 1fr);
        height: 100%;
        min-height: 480px;
      }
      .shell.context-open {
        grid-template-columns: 260px minmax(0, 1fr) 290px;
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
        margin-bottom: 4px;
      }
      .skill-row,
      .instance-row,
      .draft-item,
      .search-hit,
      .edge-link {
        width: 100%;
        text-align: left;
        border: none;
        border-radius: 4px;
        padding: 4px 6px;
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 6px;
      }
      .skill-row:hover,
      .instance-row:hover,
      .draft-item:hover,
      .search-hit:hover,
      .edge-link:hover {
        background: var(--vscode-list-hoverBackground, #F1F5F9);
      }
      .active {
        background: var(--vscode-editor-inactiveSelectionBackground, #E2E8F0);
        font-weight: 600;
      }
      .instance-list {
        padding-left: 14px;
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
        overflow-wrap: anywhere;
        font-weight: 500;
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
    `]}get hasUnsavedRaw(){return this.rawMode&&this.rawContent!==this.rawBaseline}navigate(e){return this.activeView=e,this.rawMode=!1,this.rawContent="",this.rawBaseline="",this.activePage=void 0,this.activePageModel=void 0,this.neighbours=void 0,this.activeDraft=void 0,this.activeDraftDiff=void 0,this.diffError="",this.confirmDiscard=!1,this.errorMessage="",this.statusMessage="",++this.loadGeneration}reportError(e){this.errorMessage=e}showPage(e,t){let s=e.page?.skill??t.split("/")[1]??"",i=this.skills.find(a=>a.id===s)??Io(s);this.activePage=e,this.activePageModel=mn(e,i),this.rawContent=e.content??e.body??"",this.rawBaseline=this.rawContent}async refreshLive(){if(!this.transport||this.hasUnsavedRaw||this.saving||this.deciding)return;await this.bootstrap({preserveView:!0});let e=this.activeView;if(e.kind!=="page"||!this.activePage)return;let t=this.loadGeneration,s=await this.transport.expand(e.pageId,!0,!0).catch(()=>{});!s||t!==this.loadGeneration||this.hasUnsavedRaw||this.saving||s.content_sha256!==this.activePage?.content_sha256&&this.showPage(s,e.pageId)}updated(e){e.has("transport")&&this.transport&&this.transport!==this.lastTransport&&(this.lastTransport=this.transport,this.bootstrap())}async bootstrap(e={}){let t=this.transport;if(!t)return;let s=++this.bootstrapGeneration;e.preserveView||(this.errorMessage="");try{let[i,a,l]=await Promise.all([t.listTools().catch(()=>[]),t.listSkills(),t.listRuntimes?t.listRuntimes().catch(()=>({runtimes:[]})):Promise.resolve({runtimes:[]})]);if(s!==this.bootstrapGeneration)return;this.skills=a,this.runtimes=l.runtimes??[],this.canListDrafts=i.includes("list_drafts");let d=new Set,p=a.filter(m=>!this.isDataFeedSkill(m)),f=await Promise.all(p.map(async m=>{try{let y=await t.listInstances(m.id);return[m.id,y.instances]}catch{return d.add(m.id),[m.id,[]]}})),g=!1,v=this.canListDrafts?await t.listDrafts().catch(()=>(g=!0,[])):[];if(s!==this.bootstrapGeneration)return;this.instancesBySkill=Object.fromEntries(f),this.loadedSkills=Object.fromEntries(p.map(m=>[m.id,!0])),this.failedSkills=d,this.drafts=v,this.draftsFailed=g,this.loaded=!0,e.preserveView||(this.initialPageId?await this.openPage(this.initialPageId):this.initialSkillId?this.openSkill(this.initialSkillId):this.initialDraftId&&await this.openDraft(this.initialDraftId))}catch(i){this.errorMessage=i instanceof Error?i.message:String(i)}}isDataFeedSkill(e){return!et(e.id)&&e.role==="helper"&&e.backend?.kind==="sql_view"}get userSkills(){return this.skills.filter(e=>!et(e.id)&&!this.isDataFeedSkill(e)).sort((e,t)=>{let s=e.role==="report"?0:1,i=t.role==="report"?0:1;return s-i})}get dataFeedSkills(){return this.skills.filter(e=>this.isDataFeedSkill(e))}get systemSkills(){return this.skills.filter(e=>et(e.id))}instanceLabel(e,t){let s=e.frontmatter??{};if(typeof s.title=="string"&&s.title.trim())return s.title.trim();if(typeof s.name=="string"&&s.name.trim())return s.name.trim();let i=z(e.page_id,t);return typeof s.description=="string"&&s.description.trim()?`${i} \xB7 ${s.description.trim()}`:i||(e.page_id.split("/").pop()?.replace(/\.md$/i,"")??e.page_id)}async ensureSkillInstances(e){let t=this.transport;if(!(!t||this.loadedSkills[e]||this.loadingSkills[e])){this.loadingSkills={...this.loadingSkills,[e]:!0};try{let s=await t.listInstances(e);if(this.instancesBySkill={...this.instancesBySkill,[e]:s.instances},this.loadedSkills={...this.loadedSkills,[e]:!0},this.failedSkills.has(e)){let i=new Set(this.failedSkills);i.delete(e),this.failedSkills=i}}catch{let s=new Set(this.failedSkills);s.add(e),this.failedSkills=s}finally{let{[e]:s,...i}=this.loadingSkills;this.loadingSkills=i}}}resolvePageTitle(e,t){if(t&&t.trim()&&t.trim()!==e)return t.trim();for(let i of Object.values(this.instancesBySkill)){let a=i.find(l=>l.page_id===e);if(a){let l=a.frontmatter?.title??a.frontmatter?.name;if(typeof l=="string"&&l.trim())return l.trim()}}return(e.split("/").pop()??e).replace(/\.md$/i,"")}findInstance(e,t){let s=t&&this.instancesBySkill[t]?[this.instancesBySkill[t]]:Object.values(this.instancesBySkill);for(let i of s){let a=i.find(l=>l.page_id===e||t&&z(l.page_id,t)===e);if(a)return a}}edgeTitle(e){return this.resolvePageTitle(this.findInstance(e.page_id,e.skill)?.page_id??e.page_id,e.title)}async openEdge(e){this.contextOpen=!1,e.skill&&!e.page_id.includes("/")?await this.openWikilink(`[[${e.skill}::${e.page_id}]]`):await this.openPage(e.page_id)}isNewPageDraft(e){return!e.base_sha256&&!this.findInstance(e.target_page_id)}async onSearchInput(e){let t=e.target.value;this.searchQuery=t;let s=++this.searchGeneration,i=t.trim();if(!i||!this.transport){this.searchHits=[],this.searching=!1;return}this.searching=!0;try{let a=await this.transport.search(i);s===this.searchGeneration&&(this.searchHits=a.hits)}catch(a){s===this.searchGeneration&&(this.errorMessage=K(a))}finally{s===this.searchGeneration&&(this.searching=!1)}}async openPage(e){let t=this.transport;if(!t)return;let s=this.navigate({kind:"page",pageId:e});try{let[i,a]=await Promise.all([t.expand(e,!0,!0,!0),t.neighbours(e,"both").catch(()=>({page_id:e,inbound:[],outbound:[]}))]);if(s!==this.loadGeneration)return;this.neighbours=a,this.showPage(i,e)}catch(i){s===this.loadGeneration&&(this.errorMessage=K(i))}}openSkill(e){this.navigate({kind:"skill",skillId:e})}async openDraft(e){let t=this.transport;if(!t)return;let s=this.navigate({kind:"draft",draftId:e}),i="";try{let[a,l]=await Promise.all([t.getDraft(e),t.diffDraft?t.diffDraft(e).catch(f=>{i=K(f)}):Promise.resolve(void 0)]);if(s!==this.loadGeneration)return;this.activeDraft=a,this.activeDraftDiff=l,this.diffError=i;let d=this.findInstance(a.target_page_id),p=d?this.resolvePageTitle(d.page_id):void 0;this.draftTab=ar(a,l,p).defaultTab}catch(a){s===this.loadGeneration&&(this.errorMessage=K(a))}}async openWikilink(e){let t=this.transport;if(!t)return;let s=this.loadGeneration;try{let i=await t.resolve(e);if(s!==this.loadGeneration)return;i.exists&&i.page?.page_id?await this.openPage(i.page.page_id):this.errorMessage=`Unresolved wikilink: ${e}`}catch(i){this.errorMessage=i instanceof Error?i.message:String(i)}}async saveRaw(){let e=this.transport,t=this.activePage;if(!e||!t?.page?.page_id)return;let s=this.loadGeneration;this.saving=!0,this.errorMessage="",this.statusMessage="";try{let i=this.skills.find(l=>l.id===t.page?.skill),a=await e.updatePage(t.page.page_id,this.rawContent,t.content_sha256??"",i?.autonomy);if(s!==this.loadGeneration)return;if(a.held_for_review)this.rawBaseline=this.rawContent,this.statusMessage="Change held for review as a pending draft.";else{let l=await e.expand(t.page.page_id,!0,!0,!0);if(s!==this.loadGeneration)return;this.showPage(l,t.page.page_id),this.statusMessage=`Saved${a.new_version?` (${a.new_version})`:""}.`}}catch(i){s===this.loadGeneration&&(this.errorMessage=K(i))}finally{this.saving=!1}}async decideDraft(e,t){if(!this.transport||this.deciding)return;let s=this.loadGeneration,i=vr(e);this.deciding=!0,this.confirmDiscard=!1,this.errorMessage="";try{if((t==="approve"?await this.transport.promoteDraft(e.draft_id):await this.transport.discardDraft(e.draft_id))?.ok===!1)throw new Error(`The draft could not be ${t==="approve"?"approved":"discarded"}.`);this.drafts=this.drafts.filter(l=>l.draft_id!==e.draft_id),s===this.loadGeneration&&this.navigate({kind:"home"}),this.statusMessage=`${t==="approve"?"Approved":"Discarded"}: ${i}`,await this.bootstrap({preserveView:!0})}catch(a){this.errorMessage=K(a)}finally{this.deciding=!1}}toggleSkillExpanded(e){let t=!this.expandedSkills[e];this.expandedSkills={...this.expandedSkills,[e]:t},t&&this.ensureSkillInstances(e)}buildOverview(){let e=this.userSkills,t=[{id:"open",title:"Skills",tone:"neutral",headline:`${e.length} skill${e.length===1?"":"s"}`,empty:"No skills loaded yet.",items:e.slice(0,6).map(s=>({key:`skill:${s.id}`,label:s.title??s.id,detail:s.summary??s.description,tone:"neutral"}))}];return this.canListDrafts&&t.push({id:"decisions",title:"Pending Drafts",tone:this.drafts.length||this.draftsFailed?"attention":"ok",headline:this.draftsFailed?"Could not load drafts":this.drafts.length?`${this.drafts.length} waiting for review`:"All caught up",empty:this.draftsFailed?"Refresh to try again.":"No drafts waiting for review.",items:this.drafts.map(s=>({key:`draft:${s.draft_id}`,label:vr(s),detail:`${this.isNewPageDraft(s)?"New page":"Update"} \xB7 ${s.reason??s.target_page_id}`,tone:"attention"}))}),{updatedAt:new Date().toISOString(),focusOn:!1,tiles:t}}buildContextDetails(){let e=this.activePage;if(!e?.page)return;let t=Object.entries(e.frontmatter??{}).filter(([s,i])=>!_t.has(s)&&Et(i).trim()!=="").slice(0,8).map(([s,i])=>({k:s,v:Et(i)}));return{rootEventId:"explorer",nodeId:e.page.page_id,detail:{kindLabel:e.page.page_kind,title:typeof e.frontmatter.title=="string"?e.frontmatter.title:e.page.slug??e.page.page_id,rows:[...t,...e.page.last_written_by?[{k:"Last written by",v:e.page.last_written_by}]:[]],sideTitle:"",side:[]}}}openTrigger(e,t="",s="run"){this.triggerSkill=e,this.triggerPageId=t,this.triggerMode=s,this.triggerOpen=!0}get pageCapabilities(){return["show-raw","open-wikilink","open-page","view-skill","start-skill","refresh",...this.hostCapabilities]}askHost(e,t){te(this.hostCapabilities,e)&&this.dispatchEvent(new CustomEvent(`escurel-${e}`,{detail:t,bubbles:!0,composed:!0}))}onDetailsMessage(e){let t=e.detail;t.type==="details-action"&&t.message.type==="open-wikilink"&&this.openWikilink(t.message.wikilink)}onPageMessage(e){let t=e.detail;if(t.type==="show-runs"){let s=this.activePage?.page?.page_id;s&&this.askHost("show-runs",{pageId:s})}else if(t.type==="open-run")this.askHost("open-run",{runId:t.runId});else if(t.type==="open-thread")this.askHost("open-thread",{rootEventId:t.rootEventId});else if(t.type==="refresh")this.activeView.kind==="page"&&this.openPage(this.activeView.pageId);else if(t.type==="show-raw")this.rawMode=!0;else if(t.type==="open-wikilink")this.openWikilink(t.wikilink);else if(t.type==="open-page"||t.pageId){let s=t.pageId;s&&this.openPage(s)}else if(t.type==="view-skill"){let s=t.skill||this.activePage?.page?.skill;s&&this.openSkill(s)}else if(t.type==="start-skill"){let s=t.mode==="plan"?"plan":"run",i=this.activePage?.page?.page_id??"";this.openTrigger(t.skill,i,s)}}onOverviewMessage(e){let t=e.detail;t.type==="refresh"?this.bootstrap():t.type==="open"&&t.key&&(t.key.startsWith("skill:")?this.openSkill(t.key.slice(6)):t.key.startsWith("draft:")?this.openDraft(t.key.slice(6)):t.key.startsWith("page:")&&this.openPage(t.key.slice(5)))}renderSkillItem(e){let t=this.instancesBySkill[e.id]??[],s=!!this.expandedSkills[e.id],i=this.activeView.kind==="skill"&&this.activeView.skillId===e.id,a=!!this.loadedSkills[e.id],l=!!this.loadingSkills[e.id],d=this.failedSkills.has(e.id)?"\u2014":l?"\u2026":a?String(t.length):"feed";return o`
      <li class="skill-group">
        <button
          class=${`skill-row ${i?"active":""}`}
          @click=${()=>{this.toggleSkillExpanded(e.id),this.openSkill(e.id)}}
        >
          <span>${s?"\u25BE":"\u25B8"} ${e.title??e.id}</span>
          <span class="count-badge">${d}</span>
        </button>
        ${s?o`
              <ul class="list instance-list">
                ${l&&!t.length?o`<li class="muted" style="padding:4px 6px;">Loading…</li>`:t.map(p=>{let f=this.activeView.kind==="page"&&this.activeView.pageId===p.page_id,g=this.instanceLabel(p,e.id);return o`
                        <li>
                          <button
                            class=${`instance-row ${f?"active":""}`}
                            @click=${()=>void this.openPage(p.page_id)}
                          >
                            <span>${g}</span>
                          </button>
                        </li>
                      `})}
              </ul>
            `:c}
      </li>
    `}renderDraftFieldValue(e,t){let s=xn(e,t);if(!s)return o`—`;let i=/\[\[([^\]]+)\]\]/g;if(!i.test(s))return o`${s}`;i.lastIndex=0;let a=[],l=0,d;for(;(d=i.exec(s))!==null;){d.index>l&&a.push(s.slice(l,d.index));let p=(d[1]??"").trim(),[f,g]=p.includes("::")?p.split("::",2):["",p],m=(f?this.instancesBySkill[f]??[]:[]).find(T=>T.page_id===g||T.page_id.endsWith(`/${g}.md`)||T.frontmatter?.id===g),F=(typeof m?.frontmatter?.title=="string"?m.frontmatter.title.trim():typeof m?.frontmatter?.name=="string"?m.frontmatter.name.trim():"")||(m?z(m.page_id):g??p);a.push(o`<button
          type="button"
          class="wikilink-chip"
          title=${p}
          @click=${()=>void(m?this.openPage(m.page_id):this.openWikilink(p))}
        >
          ${F}
        </button>`),l=d.index+d[0].length}return l<s.length&&a.push(s.slice(l)),o`${a}`}renderDraftsSection(e=!1){return this.canListDrafts?o`
      <section class=${`drafts-section${e?" is-urgent":""}`}>
        <div class="section-heading">
          <span>Pending Drafts</span>
          <span class="count-badge">${this.draftsFailed?"\u2014":this.drafts.length}</span>
        </div>
        ${this.drafts.length?o`
              <ul class="list">
                ${this.drafts.map(t=>{let s=this.activeView.kind==="draft"&&this.activeView.draftId===t.draft_id,i=t.author==="anonymous"?"Local agent":t.author;return o`
                    <li>
                      <button
                        class=${`draft-item ${s?"active":""}`}
                        title=${t.target_page_id}
                        @click=${()=>void this.openDraft(t.draft_id)}
                      >
                        <span class="item-stack">
                          <span class="item-title">${vr(t)}</span>
                          <span class="item-sub"
                            >${[i,J(t.created_at)].filter(Boolean).join(" \xB7 ")}</span
                          >
                        </span>
                        <span class="tag">${this.isNewPageDraft(t)?"New":"Update"}</span>
                      </button>
                    </li>
                  `})}
              </ul>
            `:o`<p class="muted">
              ${this.draftsFailed?"Drafts could not be loaded.":"No pending drafts."}
            </p>`}
      </section>
    `:c}renderCatalogue(){let e=this.userSkills,t=this.dataFeedSkills,s=this.systemSkills,i=this.activeView.kind==="skill"&&t.some(d=>d.id===this.activeView.skillId),a=this.activeView.kind==="skill"&&et(this.activeView.skillId),l=this.canListDrafts&&this.drafts.length>0;return o`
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
                ${this.searchHits.length?this.searchHits.map(d=>o`
                        <button
                          class="search-hit"
                          @click=${()=>void this.openPage(d.page_id)}
                        >
                          <span class="hit-title">${d.slug??d.page_id}</span>
                          <span class="hit-snippet">${d.snippet}</span>
                        </button>
                      `):o`<p class="muted">No matching pages.</p>`}
              </section>
            `:c}

        ${l?this.renderDraftsSection(!0):c}

        <section>
          <div class="section-heading"><span>Skills</span></div>
          <ul class="list">
            ${e.map(d=>this.renderSkillItem(d))}
          </ul>
          ${t.length?o`
                <details class="system-skills data-feeds" ?open=${i}>
                  <summary>Data feeds (${t.length})</summary>
                  <ul class="list">
                    ${t.map(d=>this.renderSkillItem(d))}
                  </ul>
                </details>
              `:c}
          ${s.length?o`
                <details class="system-skills" ?open=${a}>
                  <summary>System skills (${s.length})</summary>
                  <ul class="list">
                    ${s.map(d=>this.renderSkillItem(d))}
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
          <div class="doc-measure">
            ${t}
            <escurel-overview
              .view=${this.loaded?this.buildOverview():void 0}
              .hostCapabilities=${["refresh","open"]}
              @escurel-message=${this.onOverviewMessage}
            ></escurel-overview>
          </div>
        </main>
      `;if(e.kind==="skill"){let i=this.skills.find(l=>l.id===e.skillId),a=i?Cn(i,this.instancesBySkill[i.id]??[],[]):void 0;return o`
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
            </div>
          </div>
          <div class="doc-measure">
            ${t}
            <escurel-skill-page
              .model=${a}
              .hostCapabilities=${["open-page","start-skill"]}
              @escurel-message=${l=>{l.detail.type==="open-page"&&l.detail.pageId?this.openPage(l.detail.pageId):l.detail.type==="start-skill"&&l.detail.skill&&this.openTrigger(l.detail.skill,"",l.detail.mode==="plan"?"plan":"run")}}
            ></escurel-skill-page>
          </div>
        </main>
      `}if(e.kind==="draft"){let i=this.activeDraft,a=i?this.findInstance(i.target_page_id):void 0,l=a?this.resolvePageTitle(a.page_id):void 0,d=i?ar(i,this.activeDraftDiff,l):void 0,p=!!d?.renderedBody,f=!!(d?.truncated&&!(d.isNewPage&&p)),g=this.draftTab==="changes"&&d&&(d.isNewPage||d.blockChanges.length===0)&&p?"preview":this.draftTab,v=i?.author==="anonymous"?"Local agent":i?.author??"";return o`
        <main class="pane-document">
          <div class="doc-measure">
          ${t}
          ${i&&d?o`
                <section class=${`draft-hero is-${d.verdict}`} aria-label="Approval decision">
                  <div class="draft-hero-top">
                    <div class="draft-hero-main">
                      <div class="draft-verdict-row">
                        <span class=${`draft-verdict-pill is-${d.verdict}`}>
                          ${d.verdictLabel}
                        </span>
                        <span class="muted">
                          Proposed by ${v}${i.created_at?` \xB7 ${J(i.created_at)}`:""}
                        </span>
                      </div>
                      <h1 class="draft-hero-title">${d.headline}</h1>
                      <p class="draft-impact">${d.effectSummary}</p>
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
                        @click=${()=>void this.decideDraft(i,"approve")}
                      >
                        ${d.approveLabel}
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
                  ${d.reason?o`<div class="draft-reason-callout">
                        <span class="draft-reason-label">Why</span>
                        <span>${d.reason}</span>
                      </div>`:c}
                  ${this.confirmDiscard?Ae({message:"Discard this draft?",detail:"The proposed change is dropped. The current page stays as it is.",button:"Discard draft"},()=>void this.decideDraft(i,"discard"),()=>{this.confirmDiscard=!1}):c}
                </section>
                ${this.diffError?o`<div class="banner error" role="alert">
                      Could not load the list of changes: ${this.diffError} Read the full Markdown
                      below before you decide.
                    </div>`:c}
                ${f?o`<div class="banner" role="note">
                      Preview shortened. The full proposed text is below.
                    </div>`:c}
                <div class="draft-structured-diff">
                  ${d.baseMoved?o`<div class="diff-badge warn">Target changed since draft — promotion may need a merge.</div>`:c}
                  ${d.keyFields.length?o`
                        <div class="section-heading">
                          <span>${d.isNewPage?"Key fields":"Changed fields"}</span>
                        </div>
                        <div class="draft-fields-grid">
                          ${d.keyFields.map(m=>o`
                              <div class=${`draft-field-card ${m.kind}`}>
                                <span class="draft-field-label" title=${m.key}>${m.label}</span>
                                <span class="draft-field-value">
                                  ${m.kind==="changed"?o`<span class="draft-field-from">${this.renderDraftFieldValue(m.key,m.fromText)}</span><span class="draft-field-to">→ ${this.renderDraftFieldValue(m.key,m.toText)}</span>`:m.kind==="removed"?o`<span class="draft-field-from">${this.renderDraftFieldValue(m.key,m.fromText)}</span>`:m.kind==="added"?o`<span class="draft-field-to">+ ${this.renderDraftFieldValue(m.key,m.toText)}</span>`:o`${this.renderDraftFieldValue(m.key,m.toText)}`}
                                </span>
                              </div>
                            `)}
                        </div>
                      `:c}
                  ${!d.isNewPage&&d.blockChanges.length||p?o`
                        ${!d.isNewPage&&d.blockChanges.length&&p?o`<div class="draft-tabs" role="tablist" aria-label="Draft content view">
                              <button
                                type="button"
                                role="tab"
                                aria-selected=${g==="changes"?"true":"false"}
                                class=${`draft-tab-btn${g==="changes"?" active":""}`}
                                @click=${()=>{this.draftTab="changes"}}
                              >
                                Changes (${d.blockChanges.length})
                              </button>
                              <button
                                type="button"
                                role="tab"
                                aria-selected=${g==="preview"?"true":"false"}
                                class=${`draft-tab-btn${g==="preview"?" active":""}`}
                                @click=${()=>{this.draftTab="preview"}}
                              >
                                Rendered preview
                              </button>
                            </div>`:c}
                        ${g==="changes"&&!d.isNewPage&&d.blockChanges.length?o`
                              ${d.blockChanges.map(m=>o`
                                  <div class="diff-block-card">
                                    <div class="diff-block-head">
                                      <span class=${`diff-kind-pill ${m.kind}`}>${m.kindLabel}</span>
                                      <span>${m.anchor}</span>
                                    </div>
                                    <div class="diff-block-body">${m.preview}</div>
                                  </div>
                                `)}
                            `:p?o`<div
                                class="draft-preview-card md"
                                @escurel-wikilink=${m=>void this.openWikilink(m.detail)}
                              >
                                ${Z(d.renderedBody)}
                              </div>`:c}
                      `:c}
                </div>
                <div class="draft-diff">
                  <details
                    class="raw-draft-details"
                    ?open=${!this.activeDraftDiff||!d.keyFields.length&&!d.blockChanges.length&&!p||f}
                  >
                    <summary>Raw proposed Markdown &amp; technical details</summary>
                    <escurel-review-preview
                      .view=${{sections:[{id:"draft-summary",title:"Technical summary",blocks:[{type:"facts",rows:[{label:"Target",value:i.target_page_id},{label:"Draft ID",value:i.draft_id},{label:"Author",value:v},{label:"Status",value:i.status},...i.base_sha256?[{label:"Base SHA",value:i.base_sha256.slice(0,16)}]:[],...d.boilerplateFields.length?[{label:"Metadata",value:d.boilerplateFields.map(m=>`${m.key}: ${m.toText??m.fromText??""}`).join(" \xB7 ")}]:[]]}]}],actions:[],forms:[]}}
                    ></escurel-review-preview>
                    <pre>${i.content}</pre>
                  </details>
                </div>
              `:this.errorMessage?c:o`<p class="muted loading-note">Loading draft…</p>`}
          </div>
        </main>
      `}let s=(this.neighbours?.inbound?.length??0)+(this.neighbours?.outbound?.length??0);return o`
      <main class="pane-document">
        <div class="doc-toolbar">
          <span class="muted doc-path" title=${e.pageId}>${tr(e.pageId)}</span>
          <div class="toolbar-actions">
            <button
              type="button"
              class="context-toggle"
              data-action="toggle-context"
              aria-expanded=${this.contextOpen?"true":"false"}
              @click=${()=>{this.contextOpen=!this.contextOpen}}
            >
              ${s>0?`Info (${s})`:"Info"}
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
                    ?disabled=${this.saving}
                    @click=${()=>void this.saveRaw()}
                  >
                    ${this.saving?"Saving\u2026":"Save"}
                  </button>
                `:c}
          </div>
        </div>
        ${t}
        ${this.rawMode?o`
              <div class="raw-wrap">
                <textarea
                  class="raw-editor"
                  aria-label="Raw Markdown editor"
                  .value=${this.rawContent}
                  @input=${i=>{this.rawContent=i.target.value}}
                ></textarea>
              </div>
            `:this.errorMessage&&!this.activePageModel?c:o`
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
    `}renderContextRail(){let e=this.activeView.kind==="page"?void 0:this.buildContextDetails(),t=this.neighbours?.inbound??[],s=this.neighbours?.outbound??[],i=this.activePage,a=this.activeView,l=a.kind==="skill"?this.skills.find(d=>d.id===a.skillId):void 0;return o`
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
        ${a.kind==="page"&&i?.page?o`
              <div class="context-card">
                <h3>Provenance</h3>
                <dl class="meta-dl">
                  <dt>Skill</dt>
                  <dd>${i.page.skill}</dd>
                  <dt>Review</dt>
                  <dd>${this.skills.find(d=>d.id===i.page?.skill)?.autonomy??"review"}</dd>
                  ${i.page.last_written_by?o`<dt>Updated by</dt>
                        <dd>${i.page.last_written_by}</dd>`:c}
                </dl>
                ${i.content_sha256?o`<details class="tech-meta">
                      <summary>Technical details</summary>
                      <dl class="meta-dl">
                        <dt>Page ID</dt>
                        <dd>${i.page.page_id}</dd>
                        <dt>SHA-256</dt>
                        <dd>${i.content_sha256.slice(0,16)}</dd>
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
                        <dd>${z(this.activeDraft.target_page_id)}</dd>
                        <dt>Status</dt>
                        <dd>${this.activeDraft.status}</dd>
                        <dt>Author</dt>
                        <dd>${this.activeDraft.author==="anonymous"?"Local agent":this.activeDraft.author}</dd>
                      `:l?o`
                          <dt>Skill</dt>
                          <dd>${l.id}</dd>
                          <dt>Records</dt>
                          <dd>${(this.instancesBySkill[l.id]??[]).length}</dd>
                          <dt>Review</dt>
                          <dd>${l.autonomy??"review"}</dd>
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
                  ${t.map(d=>o`
                      <li>
                        <button
                          class="edge-link"
                          title=${d.page_id}
                          @click=${()=>void this.openEdge(d)}
                        >
                          <span class="item-stack">
                            <span class="item-title">← ${this.edgeTitle(d)}</span>
                            <span class="item-sub">${z(d.page_id)}</span>
                          </span>
                        </button>
                      </li>
                    `)}
                </ul>
              `:o`<p class="muted">No inbound backlinks.</p>`}
        </div>

        <div class="context-card">
          <h3>Outbound links (${s.length})</h3>
          ${s.length?o`
                <ul class="list">
                  ${s.map(d=>o`
                      <li>
                        <button
                          class="edge-link"
                          title=${d.page_id}
                          @click=${()=>void this.openEdge(d)}
                        >
                          <span class="item-stack">
                            <span class="item-title">→ ${this.edgeTitle(d)}</span>
                            <span class="item-sub">${z(d.page_id)}</span>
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
    `}};u([b({attribute:!1})],_.prototype,"hostCapabilities",2),u([b({attribute:!1})],_.prototype,"transport",2),u([b({type:String})],_.prototype,"initialPageId",2),u([b({type:String})],_.prototype,"initialSkillId",2),u([b({type:String})],_.prototype,"initialDraftId",2),u([h()],_.prototype,"skills",2),u([h()],_.prototype,"instancesBySkill",2),u([h()],_.prototype,"expandedSkills",2),u([h()],_.prototype,"loadedSkills",2),u([h()],_.prototype,"loadingSkills",2),u([h()],_.prototype,"drafts",2),u([h()],_.prototype,"canListDrafts",2),u([h()],_.prototype,"searchQuery",2),u([h()],_.prototype,"searchHits",2),u([h()],_.prototype,"searching",2),u([h()],_.prototype,"activeView",2),u([h()],_.prototype,"activePage",2),u([h()],_.prototype,"activePageModel",2),u([h()],_.prototype,"activeDraft",2),u([h()],_.prototype,"activeDraftDiff",2),u([h()],_.prototype,"neighbours",2),u([h()],_.prototype,"contextOpen",2),u([h()],_.prototype,"rawMode",2),u([h()],_.prototype,"rawContent",2),u([h()],_.prototype,"saving",2),u([h()],_.prototype,"statusMessage",2),u([h()],_.prototype,"errorMessage",2),u([h()],_.prototype,"loaded",2),u([h()],_.prototype,"runtimes",2),u([h()],_.prototype,"triggerOpen",2),u([h()],_.prototype,"triggerSkill",2),u([h()],_.prototype,"triggerPageId",2),u([h()],_.prototype,"triggerMode",2),u([h()],_.prototype,"deciding",2),u([h()],_.prototype,"confirmDiscard",2),u([h()],_.prototype,"diffError",2),u([h()],_.prototype,"draftTab",2),u([h()],_.prototype,"failedSkills",2),u([h()],_.prototype,"draftsFailed",2);function vr(n){let r=/^---\r?\n([\s\S]*?)\r?\n---/.exec(n.content??"")?.[1];return(/^(?:title|name):[ \t]*(.+)$/m.exec(r??"")?.[1]??/^#[ \t]+(.+)$/m.exec(n.content??"")?.[1])?.trim().replace(/^(["'])(.*)\1$/,"$2")||z(n.target_page_id)}function Io(n){return{id:n||"page",description:"",required_frontmatter:[],optional_frontmatter:[],is_event_typed:!1,visibility:"public",owner_field:null,backend:{kind:"git"},capabilities:{writable:!0,granularity:"page",search:"hybrid",supports_crdt:!1},layer:"overlay",autonomy:"review"}}customElements.get("escurel-knowledge-explorer")||customElements.define("escurel-knowledge-explorer",_);var es=[{kind:"tool_call",glyph:"\u2192",word:"Tool call",plural:"Tool calls"},{kind:"tool_result",glyph:"\u2190",word:"Result",plural:"Results"},{kind:"message",glyph:"\xB6",word:"Message",plural:"Messages"},{kind:"error",glyph:"!",word:"Error",plural:"Errors"},{kind:"command",glyph:"$",word:"Command",plural:"Commands"}],Jn=new Map(es.map(n=>[n.kind,n])),Oe=class extends w{constructor(){super(...arguments);this.hiddenKinds=new Set}static{this.styles=[I,$`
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
    `]}willUpdate(e){e.has("state")&&this.state?.status!=="ready"&&(this.cursor=void 0)}shown(e){return e.filter(t=>!this.hiddenKinds.has(t.kind))}toggle(e){let t=new Set(this.hiddenKinds);t.has(e)?t.delete(e):t.add(e),this.hiddenKinds=t,this.cursor=void 0}step(e,t){t!==0&&(this.cursor=Math.min(Math.max(0,e),t-1))}async begin(e){this.step(0,e),await this.updateComplete,this.renderRoot.querySelector(".step-next")?.focus()}onKey(e,t){if(this.cursor===void 0)return;let i={ArrowRight:this.cursor+1,ArrowDown:this.cursor+1,ArrowLeft:this.cursor-1,ArrowUp:this.cursor-1,Home:0,End:t-1}[e.key];i!==void 0&&(e.preventDefault(),this.step(i,t))}render(){let e=this.state;if(!e||e.status==="loading")return o`<p class="note" role="status">Loading the transcript…</p>`;if(e.status!=="ready")return o`<p
        class="transcript-empty ${e.status==="error"?"failed":""}"
        role=${e.status==="error"?"alert":"status"}
      >
        ${e.message}
      </p>`;if(e.records.length===0)return o`<p class="transcript-empty" role="status">The transcript is empty.</p>`;let t=this.shown(e.records),s=this.cursor!==void 0,i=s?t.slice(0,this.cursor+1):t,a=s?t[this.cursor]:void 0,l=new Set(e.records.map(d=>d.attempt)).size;return o`
      <div class="toolbar">
        <div class="kinds" role="group" aria-label="Show kinds">
          ${es.map(({kind:d,plural:p})=>{let f=e.records.filter(g=>g.kind===d).length;return f?o`<button
                  class="kind-filter"
                  aria-pressed=${this.hiddenKinds.has(d)?"false":"true"}
                  @click=${()=>this.toggle(d)}
                >
                  ${p} (${f})
                </button>`:c})}
        </div>
        <div class="stepper" role="group" aria-label="Replay">
          ${s?o`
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
                    ${Jn.get(a.kind).word}</span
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
              tabindex=${s?"0":c}
              @keydown=${d=>this.onKey(d,t.length)}
            >
              ${i.map(d=>{let p=Jn.get(d.kind);return o`<li
                  class="record ${d.kind==="error"?"error":""}"
                  data-kind=${d.kind}
                  aria-current=${a&&a.i===d.i?"step":c}
                >
                  <span class="offset"
                    >${d.offsetMs!==void 0?`+${hr(d.offsetMs,{tenths:!0})}`:""}</span
                  >
                  <span class="kind"
                    ><span class="glyph" aria-hidden="true">${p.glyph}</span>${p.word}</span
                  >
                  ${d.name?o`<span class="name" title=${d.digest??""}>${d.name}</span>`:c}
                  ${l>1||d.attempt>1?o`<span class="when">attempt ${d.attempt}</span>`:c}
                  <span class="summary">${d.summary}</span>
                </li>`})}
            </ol>`}
    `}};u([b({attribute:!1})],Oe.prototype,"state",2),u([h()],Oe.prototype,"hiddenKinds",2),u([h()],Oe.prototype,"cursor",2);customElements.define("escurel-run-transcript",Oe);function ts(n){if(n<1024)return`${n} B`;let r=e=>String(Math.round(e*10)/10);return n<1024*1024?`${r(n/1024)} KB`:`${r(n/(1024*1024))} MB`}function rs(n){if(n<1)return"< 1 ms";if(n<1e3)return`${Math.round(n)} ms`;let r=n/1e3;if(r<60)return`${Math.round(r*10)/10} s`;let e=Math.round(r);return`${Math.floor(e/60)} min ${e%60} s`}var Eo={list_inbox:"Read the inbox",list_events:"Read events",list_instances:"Looked up records",list_skills:"Read the skills",query_instance:"Queried records",expand:"Opened a page",read_page:"Read a page",search:"Searched",resolve:"Followed a link",neighbours:"Looked at related pages",create_draft:"Proposed a change",update_page:"Changed a page",capture_event:"Filed an event",assign_event:"Handed an event on",apply_op:"Edited a page",close_session:"Saved its edits",report_progress:"Reported progress"};function Ao(n){let r=Eo[n];if(r)return r;let e=n.replace(/[_-]+/g," ").trim();return e?e.charAt(0).toUpperCase()+e.slice(1):"Tool call"}var Po="The gateway records the size and timing of each call, not its arguments or its result.",Mo="Open a step to see what it asked and what came back. Both are shortened, and credentials are removed.";function is(n){return n.some(r=>r.argsSummary||r.resultSummary)?Mo:Po}function zt(n){if(!n)return"";try{return JSON.stringify(JSON.parse(n),null,2)}catch{return n}}function ns(n){if(n<=0)return"0";if(n<1e3)return`${Math.round(n)} ms`;if(n<6e4)return`${Math.round(n/100)/10} s`;let r=Math.round(n/1e3),e=Math.floor(r/60),t=r%60;return t===0?`${e} min`:`${e} min ${t} s`}var Fo=1e4,Lo=1,Bo=90,ss=[1,2,5,10,20,50,100,200,500,1e3,2e3,5e3,1e4,15e3,3e4,6e4,12e4,3e5,6e5,18e5,36e5],zo=1e4,Do=5;function br(n){let r=n.map(e=>Q(e.at)?.getTime());if(!(n.length===0||r.some(e=>e===void 0)))return r}function xr(n){return n.length>1&&n.every(r=>r===n[0])}function os(n,r,e){let t=Math.min(...n),s=Q(e)?.getTime();if(s===void 0||s>=t)return t;let i=Math.max(...r.map((l,d)=>n[d]+l.durationMs));return t-s>Math.max(zo,(i-t)*Do)?t:s}function as(n,r){let e=br(n);if(!e||xr(e))return;let t=os(e,n,r),s=Math.max(...n.map((i,a)=>e[a]+i.durationMs));return{zero:t,totalMs:Math.max(s-t,1)}}function ds(n){let r=br(n);return r&&xr(r)?`All ${n.length} steps ran within the same second.`:void 0}function ls(n,r){let e=as(n,r);if(!e)return;let t=ss.find(i=>e.totalMs/i<=5)??ss.at(-1),s=[];for(let i=0;i<=e.totalMs;i+=t){let a=i/e.totalMs*100;a<=Bo&&s.push({percent:a,label:ns(i)})}return{totalMs:e.totalMs,ticks:s,endLabel:ns(e.totalMs)}}function cs(n,r){let e=br(n),t=Q(r)?.getTime(),s=t!==void 0&&e&&!xr(e)?os(e,n,r):t,i=n.reduce((d,p)=>Math.max(d,p.durationMs),0),a=as(n,r),l=d=>a&&a.totalMs<Fo&&d>=1&&d%1e3!==0?`${Math.round(d)} ms`:rs(d);return n.map((d,p)=>{let f=Q(d.at)?.getTime(),g=d.status==="error"||d.status==="rejected",v=i>0?Math.round(d.durationMs/i*100):0,m=0,y=v;return a&&f!==void 0&&(y=Math.min(100,Math.max(d.durationMs/a.totalMs*100,Lo)),m=Math.min((f-a.zero)/a.totalMs*100,100-y)),{seq:d.seq,ordinal:p+1,tool:d.tool,label:Ao(d.tool),outcome:d.status==="error"?"failed":d.status,failed:g,detail:d.errorCode??"",offset:s!==void 0&&f!==void 0?`+${l(Math.max(0,f-s))}`.replace("+< 1 ms","+0 ms"):"",duration:rs(d.durationMs),barPercent:v,leftPercent:m,widthPercent:y,sizes:`sent ${ts(d.bytes.request)} \xB7 received ${ts(d.bytes.response)}`,args:zt(d.argsSummary),result:zt(d.resultSummary)}})}var ps={ATTRIBUTE:1,CHILD:2,PROPERTY:3,BOOLEAN_ATTRIBUTE:4,EVENT:5,ELEMENT:6},us=n=>(...r)=>({_$litDirective$:n,values:r}),Dt=class{constructor(r){}get _$AU(){return this._$AM._$AU}_$AT(r,e,t){this._$Ct=r,this._$AM=e,this._$Ci=t}_$AS(r,e){return this.update(r,e)}update(r,e){return this.render(...e)}};var yr=class extends Dt{constructor(e){super(e);this.prev=new Map;if(e.type!==ps.ELEMENT)throw new Error("cspStyle() can only be used in element position (<div ${cspStyle(...)}>).")}render(e){return ne}update(e,[t]){let i=e.element.style,a=new Map;for(let[l,d]of Object.entries(t))d==null||d===""||a.set(l,String(d));for(let l of this.prev.keys())a.has(l)||i.removeProperty(l);for(let[l,d]of a)this.prev.get(l)!==d&&i.setProperty(l,d);return this.prev=a,ne}},ee=us(yr);var Oo=n=>n.slice(-6);function hs(n){let r=n.targetPageId?z(n.targetPageId):"";return{title:n.skill&&r?`${n.skill} on ${r}`:n.skill||`Run ${Oo(n.runId)}`,id:n.runId}}var No=new Set(["processed","failed","dead_letter","cancelled"]);function gs(n,r){return n==="in_progress"&&No.has(r)?"unfinished":n}var Ot=n=>Math.round(n).toLocaleString("en-US");function fs(n){let r=(e,t)=>`${e.toFixed(1).replace(/\.0$/,"")}${t}`;return n<1e3?String(Math.round(n)):n<1e6?r(n/1e3,"k"):r(n/1e6,"M")}function Ho(n){return n===0?"$0":n>=1?`$${n.toFixed(2)}`:`$${Number(n.toPrecision(2))}`}var Vo="cost unavailable";function ms(n){let r=n.costUsd!==void 0?Ho(n.costUsd):Vo,e=n.model?`model ${n.model}`:void 0,t=`${Ot(n.inputTokens)} input tokens`,s=`${Ot(n.outputTokens)} output tokens`;return{text:[`${fs(n.inputTokens)} in`,`${fs(n.outputTokens)} out`,r].filter(Boolean).join(" \xB7 "),label:`Cost: ${[t,s,r,e].filter(Boolean).join(", ")}`,title:[`Input ${Ot(n.inputTokens)} tokens`,`output ${Ot(n.outputTokens)} tokens`,r,e].filter(Boolean).join(" \xB7 ")}}var Wo={completed:"\u2713",in_progress:"\u25D0",pending:"\u25CB",blocked:"!",unfinished:"\u25CC"},qo=n=>{switch(Qn(n)){case"check":return ye();case"sync":return Le();case"cross":return Mt();default:return Fe()}};function Uo(n){return n.disposition==="unconfirmed"?"Unconfirmed tool outcome":n.currentUnavailable?"Recorded outcome; current page or draft unavailable":n.branch?"Current base page unavailable":"Recorded outcome; the page was not named"}var X=class extends w{constructor(){super(...arguments);this.tab="details";this.steerText="";this.steerPending=!1;this.transcriptAsked=!1;this.loadingMore=!1;this.controlPending=!1}static{this.styles=[I,Ee,$`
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
      .plan-step {
        display: flex;
        align-items: baseline;
        gap: 8px;
      }
      .plan-step.blocked {
        color: var(--vscode-editorWarning-foreground);
        font-weight: 600;
      }
      .plan-step .glyph {
        width: 1.2em;
        text-align: center;
      }
      .plan-step .step-status {
        color: var(--escurel-muted);
      }
      .plan-step.blocked .step-status {
        color: inherit;
      }
      .plan-step.unfinished {
        color: var(--escurel-muted);
      }
      .run-id {
        color: var(--escurel-muted);
        font-size: 0.8em;
        font-weight: normal;
      }
      .summary {
        white-space: pre-wrap;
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
    `]}willUpdate(e){e.has("view")&&(this.loadingMore=!1,this.confirming=void 0,this.releaseControls(),this.transcriptAsked&&this.transcript?.status==="pending"&&this.view&&this.view.status!=="running"&&this.send({type:"load-transcript"})),e.has("steerReply")&&this.steerReply&&(this.steerPending=!1,this.steerReply.sent&&(this.steerText=""))}openTab(e,t=!1){this.tab=e,e==="transcript"&&!this.transcriptAsked&&(this.transcriptAsked=!0,this.transcript={status:"loading"},this.send({type:"load-transcript"})),t&&this.updateComplete.then(()=>this.renderRoot.querySelector(`#tab-${e}`)?.focus())}onTabKey(e){let t=e.key==="ArrowRight"||e.key==="ArrowLeft"?this.tab==="details"?"transcript":"details":e.key==="Home"?"details":e.key==="End"?"transcript":void 0;t&&(e.preventDefault(),this.openTab(t,!0))}sendSteer(){if(this.steerPending)return;let e=Xe(this.steerText);this.steerProblem=e,!e&&(this.steerPending=!0,this.steerReply=void 0,this.send({type:"steer",text:this.steerText}))}heldBySection(e){let t=e.heldBy;if(!t)return c;let s=ur(t.until);return o`<div data-testid="run-held-by">
      Taken by
      ${t.runtime===void 0?"a runtime (an admin sees which)":t.pageId?o`runtime
                <button
                  class="link"
                  title=${`Open ${t.pageId}`}
                  @click=${()=>this.send({type:"open-page",pageId:t.pageId})}
                >
                  ${t.runtime}
                </button>`:o`runtime ${t.runtime}`}
      ${s?o`· lease until ${s}`:c}
    </div>`}steerSection(e){let t=e.steer;if(!t||e.status!=="running")return c;if(!t.available)return o`<section class="steer" aria-label="Steer this run">
        <p class="steer-unavailable">${t.reason}</p>
      </section>`;let s=new TextEncoder().encode(this.steerText).length;return o`<section class="steer" aria-label="Steer this run">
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
        @input=${i=>{this.steerText=i.target.value,this.steerProblem&&(this.steerProblem=Xe(this.steerText))}}
        @keydown=${i=>{i.key==="Enter"&&(i.ctrlKey||i.metaKey)&&(i.preventDefault(),this.sendSteer())}}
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
          >${s.toLocaleString("en-US")} / ${rr.toLocaleString("en-US")}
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
              #${t.n}${t.requestedBy?o` · from ${t.requestedBy}`:c}${t.at?o` · ${J(t.at)}`:c}
            </div>
            <pre class="injection-text">${t.text}</pre>
          </div>`)}
    </section>`:c}disconnectedCallback(){clearTimeout(this.pendingTimer),super.disconnectedCallback()}releaseControls(){clearTimeout(this.pendingTimer),this.controlPending=!1}axis(e){let t=ls(e.calls,e.startedAt);if(!t){let s=ds(e.calls);return s?o`<p class="trace-same-time">${s}</p>`:c}return o`<div class="trace-axis" aria-hidden="true">
      ${t.ticks.map((s,i)=>o`<span class="tick ${i===0?"first":""}" ${ee({left:`${s.percent}%`})}
            >${s.label}</span
          >`)}
      <span class="axis-end">${t.endLabel}</span>
    </div>`}onControl(e,t){if(!(!t.enabled||this.controlPending)){if(ke(t.action)&&this.confirming!==t.action){this.confirming=t.action;return}this.confirming=void 0,this.controlPending=!0,clearTimeout(this.pendingTimer),this.pendingTimer=setTimeout(()=>this.releaseControls(),5e3),t.action==="fix-skill"&&e.skill?this.send({type:"view-skill",skill:e.skill}):this.send({type:"run-control",action:t.action,runId:e.runId})}}loadMore(e){this.loadingMore||(this.loadingMore=!0,this.requestUpdate(),this.send({type:"load-more-calls",after:e}))}send(e){this.dispatchEvent(new CustomEvent("escurel-message",{detail:e,bubbles:!0,composed:!0}))}controlHint(e){let t=(e.controls??[]).find(s=>!s.enabled&&s.disabledReason)?.disabledReason;return t?o`<p class="control-hint" id="control-hint">${t}</p>`:c}render(){if(this.error)return o`
        <div class="status-message error" role="alert">
          ${this.error.message}
          ${this.error.canReconnect?o`<button class="reconnect" @click=${()=>this.send({type:"refresh"})}>
                  Reconnect
                </button>`:o`<span>Close this panel and open the run again.</span>`}
        </div>
      `;let e=this.view;return e?o`
      <header>
        <h1>${hs(e).title}</h1>
        <span class="chip status-chip ${e.tone}"
          >${qo(e.status)}${se(e.status)}</span
        >
        ${e.usage?(()=>{let t=ms(e.usage);return o`<span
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
        ${this.confirming&&ke(this.confirming)?Ae(ke(this.confirming),()=>{let t=(e.controls??[]).find(s=>s.action===this.confirming);t&&this.onControl(e,t)},()=>this.confirming=void 0):c}
      </header>
      ${e.failure?o`<div class="failure-banner" role="alert">
              <strong>${e.status==="dead_letter"?"Gave up:":"Failed:"}</strong>
              ${e.failure}
            </div>`:c}
      <div class="meta">
        <span>${jn(e)}</span>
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
                ${z(e.targetPageId)}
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
    `:o`<div class="status-message" role="status">Loading run…</div>`}outputsSection(e){let t=new Set,s=[...e.calls].reverse().filter(p=>{let f=p.output;return f?!f.draftId||f.disposition==="unconfirmed"?!0:t.has(f.draftId)?!1:(t.add(f.draftId),!0):!1}).reverse(),i=s.filter(p=>p.output?.disposition==="committed").length,a=s.filter(p=>p.output?.disposition==="proposed"&&!p.output.currentUnavailable).length,l=s.filter(p=>p.output?.disposition==="discarded").length,d=s.filter(p=>p.output?.disposition==="unconfirmed").length;return o`<section class="outputs" aria-label="Outputs">
      <h2>Outputs</h2>
      <p>
        ${s.length?o`Recorded: ${i} committed ${i===1?"change":"changes"};
              ${a} ${a===1?"draft":"drafts"} awaiting review; ${l}
              discarded; ${d} unconfirmed`:"No recorded outputs \u2014 outcome unknown"}
      </p>
      ${s.map(p=>o`<div>
            ${p.output.disposition} ·
            ${p.output.draftId||(p.output.branch?p.output.basePageId:p.output.pageId)?o`<button
                    class="link output-link"
                    @click=${()=>this.send({type:"open-output",seq:p.seq})}
                  >
                    ${p.output.draftId?"Review":p.output.branch?"Open current base page":"Open current page"}
                    ${z((p.output.branch?p.output.basePageId:p.output.pageId)??p.output.draftId)}
                  </button>`:Uo(p.output)}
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
      <section aria-label="Attempts">
        <h2>Attempts</h2>
        ${e.attempts.length?e.attempts.map(t=>o`
                  <div class="attempt">
                    <div class="attempt-line">
                      <strong>#${t.n}</strong
                      ><span
                        >${J(t.startedAt)||"\u2014"} →
                        ${J(t.endedAt)||"\u2014"}</span
                      ><span>· ${At(t.startedAt,t.endedAt)||"\u2014"}</span
                      ><span>· ${t.outcome}</span>
                    </div>
                    ${t.error?o`<div class="attempt-error">${t.error}</div>`:c}
                  </div>
                `):o`<p class="muted">${Gn(e.status)}</p>`}
      </section>
      ${this.injectionsSection(e)}
      <section aria-label="Plan">
        <h2>Plan</h2>
        ${e.plan.length?e.plan.map(t=>{let s=gs(t.status,e.status);return o`
                  <div class="plan-step ${s}">
                    <span class="glyph" aria-hidden="true">${Wo[s]}</span
                    ><span>${t.step}</span
                    ><span class="step-status"
                      >${s==="unfinished"?"not finished":s.replace("_"," ")}</span
                    >
                  </div>
                `}):o`<p class="muted">${Kn(e.status)}</p>`}
      </section>
      <section aria-label="What the agent did">
        <h2>What the agent did</h2>
        ${e.calls.length?o`<p class="timeline-note">
                Each bar shows when a step ran and how long it took. ${is(e.calls)}
              </p>`:c}
        ${this.axis(e)}
        ${e.calls.length?cs(e.calls,e.startedAt).map(t=>o`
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
                        ><span ${ee({left:`${t.leftPercent}%`,width:`${t.widthPercent}%`})}></span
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
      ${e.summary?o`<section>
              <h2>Summary</h2>
              <div class="summary">${e.summary}</div>
            </section>`:c}
    </div>`}};u([b({attribute:!1})],X.prototype,"view",2),u([b({attribute:!1})],X.prototype,"error",2),u([b({attribute:!1})],X.prototype,"transcript",2),u([b({attribute:!1})],X.prototype,"steerReply",2),u([h()],X.prototype,"tab",2),u([h()],X.prototype,"steerText",2),u([h()],X.prototype,"steerProblem",2),u([h()],X.prototype,"steerPending",2),u([h()],X.prototype,"controlPending",2),u([h()],X.prototype,"confirming",2);customElements.define("escurel-run-detail",X);var jo={event:W`<path d="M9 1.5 3.5 9H8l-1 5.5L12.5 7H8z" />`,cascade:W`<path d="M3 2.5v4.5a2.5 2.5 0 0 0 2.5 2.5H12" /><path d="m9.5 7 2.5 2.5-2.5 2.5" />`,run:W`<circle cx="8" cy="8" r="6" /><path d="M6.8 5.6v4.8L10.6 8z" />`,changeset:W`<circle cx="4.5" cy="3.5" r="1.5" /><circle cx="4.5" cy="12.5" r="1.5" /><circle cx="11.5" cy="12.5" r="1.5" /><path d="M4.5 5v6M11.5 11V6.5A2 2 0 0 0 9.5 4.5H7.5" />`,page:W`<path d="M4 1.5h5l3 3v10H4z" /><path d="M9 1.5v3h3M6 8h4M6 10.5h4" />`};function vs(n){return W`<svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">${jo[n]}</svg>`}function bs(){return W`<svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false"><circle cx="8" cy="5" r="2.6" /><path d="M2.8 14c.6-3 2.7-4.4 5.2-4.4s4.6 1.4 5.2 4.4" /></svg>`}var au=.4,du=2.5;function xs(n){return Math.min(2.5,Math.max(.4,n))}function kr(n,r,e){let t=xs(e);if(n.zoom===0)return{x:n.x,y:n.y,zoom:t};let s=t/n.zoom;return{x:r.x-(r.x-n.x)*s,y:r.y-(r.y-n.y)*s,zoom:t}}function ys(n,r,e=0,t=2.5){if(n.width<=0||n.height<=0||r.width<=0||r.height<=0)return{x:0,y:0,zoom:1};let s=Math.max(1,r.width-e*2),i=Math.max(1,r.height-e*2),a=s/n.width,l=i/n.height,d=Math.min(t,xs(Math.min(a,l))),p=n.width*d,f=n.height*d;return{x:(r.width-p)/2,y:(r.height-f)/2,zoom:d}}function ks(n,r,e,t=0){let s=r.x*n.zoom+n.x,i=(r.x+r.width)*n.zoom+n.x,a=r.y*n.zoom+n.y,l=(r.y+r.height)*n.zoom+n.y,d=t,p=e.width-t,f=t,g=e.height-t,v=n.x,m=n.y;return s<d?v=n.x+(d-s):i>p&&(v=n.x-(i-p)),a<f?m=n.y+(f-a):l>g&&(m=n.y-(l-g)),{x:v,y:m,zoom:n.zoom}}function ws(n,r){let e;n.kind==="run"?e="run":n.kind==="changeset"?e="changeset":n.kind==="draft"?e="page":e=n.id===r?"event":"cascade";let t=e==="page"?n.skill:e==="run"&&n.pageId?`on ${z(n.pageId,n.skill)}`:void 0;return{type:e,label:e,icon:e,accent:e,...t?{qualifier:t}:{}}}function $s(n){switch(n){case"processed":return{text:"done",icon:"check"};case"promoted":return{text:"applied",icon:"check"};case"inbox":return{text:"waiting",icon:"clock"};case"open":return{text:"open",icon:"clock"};case"planned":return{text:"plan ready",icon:"clock"};case"running":return{text:"running",icon:"sync"};case"failed":return{text:"failed",icon:"cross"};case"dead_letter":return{text:"gave up",icon:"cross"};case"cancelled":return{text:"cancelled",icon:"cross"};case"discarded":return{text:"discarded",icon:"cross"};default:return{text:n.replaceAll("_"," "),icon:"none"}}}function _s(n){switch(n){case"processed":case"promoted":return"ok";case"failed":case"dead_letter":case"cancelled":case"discarded":return"bad";case"inbox":case"open":case"planned":case"running":return"wait";default:return"neutral"}}var Rs=n=>n<.85;function Go(n){let r=n.lanes.map(t=>t.y).sort((t,s)=>t-s),e=t=>{let s=0;return r.forEach((i,a)=>{t.y+t.height/2>=i&&(s=a)}),s};return n.nodes.filter(t=>!t.hidden).map(t=>({n:t,lane:e(t)})).sort((t,s)=>t.lane-s.lane||t.n.x-s.n.x||t.n.y-s.n.y).map(t=>t.n)}function Ts(n,r){let e=Go(r);if(e.length===0)return;let t=new Map(n.nodes.map(a=>[a.id,a])),s=e.find(a=>t.get(a.id)?.needsYou);return s?s.id:(e.find(a=>a.id===n.rootEventId)??e[0])?.id}var $r=(n,r,e)=>Math.min(e,Math.max(r,n)),wr=24;function Ss(n,r,e){let{width:t,height:s}=n.bounds,i=t>e.width,a=e.height>0&&s>e.height,l=r?n.nodes.find(g=>g.id===r):void 0;if(!l||!i&&!a)return{x:0,y:0,zoom:1};let d=0;if(i){let g=n.nodes.filter(F=>!F.hidden&&F.x<l.x).reduce((F,T)=>F===void 0||T.x>F?T.x:F,void 0),v=l.x-wr,m=g!==void 0?g-wr:void 0,y=m!==void 0&&l.x+l.width+wr-m<=e.width;d=$r(-(y?m:v),e.width-t,0)}let p=l.y+l.height/2,f=a?$r(e.height/2-p,e.height-s,0):0;return{x:d,y:f,zoom:1}}function Cs(n,r,e){let t=(s,i,a)=>{let l=s*n.zoom;if(i<=0||l<=i)return;let d=i/l;return{size:d,pos:$r(-a/l,0,1-d)}};return{h:t(r.width,e.width,n.x),v:t(r.height,e.height,n.y)}}function Is(n,r,e){if(e<=0)return 0;let t=new Set(n.nodes.filter(i=>!i.hidden).map(i=>i.x)),s=0;for(let i of t)i*r.zoom+r.x>=e&&(s+=1);return s}var Yo=40,G=class extends w{constructor(){super(...arguments);this.clock=()=>new Date;this.focusedNodeId="";this.selectedNodeId="";this.hoveredNodeId="";this.viewport={x:0,y:0,zoom:1};this.isPanning=!1;this.firstViewApplied=!1;this.areaSize={width:0,height:0};this.panStart={x:0,y:0};this.viewportStart={x:0,y:0}}static{this.styles=[I,$`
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
    `]}willUpdate(e){if(e.has("view")&&this.view?.rootEventId!==this.lastRootEventId&&(this.lastRootEventId=this.view?.rootEventId,this.firstViewApplied=!1),this.selectedNodeId&&(e.has("view")||e.has("layout"))&&!this.view?.nodes.some(t=>t.id===this.selectedNodeId)&&(this.selectedNodeId=""),e.has("focus")||e.has("layout")){let t=this.layout?.nodes.filter(i=>!i.hidden)??[];t.some(i=>i.id===this.focusedNodeId)||(this.focusedNodeId=this.focus?.first&&t.some(i=>i.id===this.focus?.first)?this.focus.first:t[0]?.id??"")}}updated(){let e=this.shadowRoot?.querySelector(".canvas-area")??void 0;if(this.observeArea(e),this.firstViewApplied||!this.layout||!this.view||!e||!e.clientWidth)return;this.firstViewApplied=!0;let t=Ss(this.layout,Ts(this.view,this.layout),{width:e.clientWidth,height:e.clientHeight});queueMicrotask(()=>{this.viewport=t})}observeArea(e){if(e===this.observedArea||(this.resizeObserver?.disconnect(),this.observedArea=e,!e))return;let t=()=>{let s=this.observedArea;s&&(s.clientWidth!==this.areaSize.width||s.clientHeight!==this.areaSize.height)&&(this.areaSize={width:s.clientWidth,height:s.clientHeight})};queueMicrotask(t),typeof ResizeObserver<"u"&&(this.resizeObserver=new ResizeObserver(t),this.resizeObserver.observe(e))}disconnectedCallback(){this.resizeObserver?.disconnect(),this.resizeObserver=void 0,this.observedArea=void 0,super.disconnectedCallback()}selectNode(e){this.selectedNodeId=e,this.focusedNodeId=e,this.panToFocusedNode()}focusNode(e){this.focusedNodeId=e,this.panToFocusedNode(),this.updateComplete.then(()=>{this.shadowRoot?.querySelector(`.card[data-node-id="${e}"]`)?.focus()})}panToFocusedNode(){let e=this.layout?.nodes.find(s=>s.id===this.focusedNodeId),t=this.shadowRoot?.querySelector(".canvas-area");if(e&&t){let s={width:t.clientWidth||800,height:t.clientHeight||600};this.viewport=ks(this.viewport,e,s,20)}}renderChip(e){let t=$s(e.text),s=t.icon==="check"?ye():t.icon==="cross"?Mt():t.icon==="sync"?Le():t.icon==="clock"?Ft():c;return o`<span class="chip ${e.tone} state-${_s(e.text)}" title=${e.text}
      >${s}${t.text}</span
    >`}fit(){if(!this.layout)return;let e=this.shadowRoot?.querySelector(".canvas-area"),t={width:e?.clientWidth||800,height:e?.clientHeight||600},s=ys(this.layout.bounds,t,20,1);this.viewport={...s,y:Math.min(s.y,Yo)}}zoomBy(e){let t=this.shadowRoot?.querySelector(".canvas-area"),s={x:(t?.clientWidth||800)/2,y:(t?.clientHeight||600)/2};this.viewport=kr(this.viewport,s,this.viewport.zoom*e)}send(e){this.dispatchEvent(new CustomEvent("escurel-message",{detail:e,bubbles:!0,composed:!0}))}handlePointerDown(e){let t=e.target;t.closest(".card")||t.closest(".toolbar")||t.closest("button")||(this.isPanning=!0,this.panStart={x:e.clientX,y:e.clientY},this.viewportStart={x:this.viewport.x,y:this.viewport.y},e.currentTarget.setPointerCapture(e.pointerId))}handlePointerMove(e){if(!this.isPanning)return;let t=e.clientX-this.panStart.x,s=e.clientY-this.panStart.y;this.viewport={...this.viewport,x:this.viewportStart.x+t,y:this.viewportStart.y+s}}handlePointerUp(e){if(this.isPanning){this.isPanning=!1;try{e.currentTarget.releasePointerCapture(e.pointerId)}catch{}}}handleWheel(e){e.preventDefault();let t=e.currentTarget.getBoundingClientRect(),s={x:e.clientX-t.left,y:e.clientY-t.top},i=e.deltaY<0?1.1:.9;this.viewport=kr(this.viewport,s,this.viewport.zoom*i)}handleCardKeydown(e,t){if(e.target===e.currentTarget)switch(e.key){case"ArrowRight":{let s=this.focus?.steps[t]?.next;s&&(e.preventDefault(),this.focusNode(s));break}case"ArrowLeft":{let s=this.focus?.steps[t]?.back;s&&(e.preventDefault(),this.focusNode(s));break}case"ArrowUp":{let s=this.focus?.steps[t]?.up;s&&(e.preventDefault(),this.focusNode(s));break}case"ArrowDown":{let s=this.focus?.steps[t]?.down;s&&(e.preventDefault(),this.focusNode(s));break}case"Enter":{e.preventDefault(),this.send({type:"open-node",nodeId:t});break}case" ":{e.preventDefault(),this.selectNode(t),this.send({type:"select-node",nodeId:t});break}case"Escape":{e.preventDefault(),this.shadowRoot?.querySelector(".toolbar button")?.focus();break}case"+":case"=":{e.preventDefault(),this.zoomBy(1.25);break}case"-":case"_":{e.preventDefault(),this.zoomBy(.8);break}case"0":{e.preventDefault(),this.fit();break}}}treeLevel(e){let t=new Map(this.view?.nodes.map(a=>[a.id,a.parent])),s=1,i=new Set;for(let a=t.get(e);a&&!i.has(a);a=t.get(a))i.add(a),s+=1;return s}renderChangesetDetails(e){let t=e.changeset;if(!t||e.emphasis!=="needs-you")return c;let s=Pt(t.at,this.clock()),i=[t.author,s].filter(Boolean).join(" \xB7 "),a=t.drafts.slice(0,4),l=t.drafts.length-a.length;return o`
      ${i?o`<div class="changeset-author" title="${t.at??""}">${i}</div>`:c}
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
    `}renderScrollbars(){if(!this.layout)return c;let e=Cs(this.viewport,this.layout.bounds,this.areaSize),t=(i,a)=>{let l=i==="h"?{left:`${a.pos*100}%`,width:`${a.size*100}%`}:{top:`${a.pos*100}%`,height:`${a.size*100}%`};return o`<div
        class="scroll-track ${i}"
        aria-hidden="true"
        @pointerdown=${d=>d.stopPropagation()}
      >
        <div
          class="scroll-thumb ${i}"
          ${ee(l)}
          @pointerdown=${d=>this.startThumbDrag(d,i)}
          @pointermove=${d=>this.moveThumbDrag(d)}
          @pointerup=${()=>this.thumbDrag=void 0}
          @pointercancel=${()=>this.thumbDrag=void 0}
        ></div>
      </div>`},s=Is(this.layout,this.viewport,this.areaSize.width);return o`${e.h?t("h",e.h):c}${e.v?t("v",e.v):c}${s>0?o`<div class="edge-fade" aria-hidden="true"></div>
            <button
              class="edge-more"
              title="Show the rest of the thread"
              @pointerdown=${i=>i.stopPropagation()}
              @click=${()=>this.panRight()}
            >
              ${s} more ${s===1?"stage":"stages"} →
            </button>`:c}`}panRight(){if(!this.layout)return;let e=this.areaSize.width||800,t=e-this.layout.bounds.width*this.viewport.zoom;this.viewport={...this.viewport,x:Math.max(t,this.viewport.x-Math.round(e*.8))}}startThumbDrag(e,t){e.stopPropagation(),this.thumbDrag={axis:t,start:t==="h"?e.clientX:e.clientY,origin:t==="h"?this.viewport.x:this.viewport.y},e.currentTarget.setPointerCapture(e.pointerId)}moveThumbDrag(e){let t=this.thumbDrag;if(!t||!this.layout)return;let s=t.axis==="h"?this.areaSize.width:this.areaSize.height,i=(t.axis==="h"?this.layout.bounds.width:this.layout.bounds.height)*this.viewport.zoom;if(s<=0)return;let a=((t.axis==="h"?e.clientX:e.clientY)-t.start)*(i/s),l=Math.min(0,s-i),d=Math.max(l,Math.min(0,t.origin-a));this.viewport=t.axis==="h"?{...this.viewport,x:d}:{...this.viewport,y:d}}renderCard(e,t,s){let i=e.id===this.focusedNodeId,a=e.id===this.selectedNodeId,l=ws(e,this.view?.rootEventId??""),d=e.emphasis==="compact",p=e.needsYou,f=[`${l.label}: ${e.title}${l.qualifier?` (${l.qualifier})`:""}`,e.subtitle,e.state,p?`needs you: ${p.text}`:void 0].filter(Boolean).join(", "),g=d||s?[`${l.label}: ${e.title}${l.qualifier?` (${l.qualifier})`:""}`,e.subtitle,e.state,p?.text,...e.meta].filter(Boolean).join(`
`):c,v=e.subtitle&&e.subtitle!==l.label?e.subtitle:void 0,m=e.children.some(y=>this.layout?.nodes.find(T=>T.id===y)?.hidden===!0);return o`
      <div
        class="card type-${l.type} ${d?"compact":""} ${p?"needs-you":""} ${a?"selected":""}"
        data-node-id="${e.id}"
        role="treeitem"
        aria-level="${this.treeLevel(e.id)}"
        aria-selected="${a?"true":"false"}"
        aria-label="${f}"
        title=${g}
        aria-expanded="${e.collapsible?m?"false":"true":c}"
        tabindex="${i?"0":"-1"}"
        ${ee({left:`${t.x}px`,top:`${t.y}px`,width:`${t.width}px`,height:`${t.height}px`})}
        @click=${()=>{this.selectNode(e.id),this.send({type:"select-node",nodeId:e.id})}}
        @dblclick=${()=>this.send({type:"open-node",nodeId:e.id})}
        @pointerenter=${()=>this.hoveredNodeId=e.id}
        @pointerleave=${()=>{this.hoveredNodeId===e.id&&(this.hoveredNodeId="")}}
        @keydown=${y=>this.handleCardKeydown(y,e.id)}
      >
        <div class="card-header">
          <span class="type-icon">${vs(l.type)}</span>
          <span class="card-title" title="${e.title}">${e.title}</span>
          ${e.collapsible?o`<button
                  class="collapse-toggle"
                  aria-label="Toggle collapse ${e.title}"
                  @click=${y=>{y.stopPropagation(),this.send({type:"toggle-collapse",nodeId:e.id})}}
                >
                  ${m?"\u25B6":"\u25BC"}
                </button>`:c}
        </div>
        ${d?o`<div class="compact-line">
                <span class="type-label">${l.label}</span>
                ${l.qualifier?o`<span class="type-qualifier" title=${l.qualifier}
                        >${l.qualifier}</span
                      >`:c}
                ${e.chips.map(y=>this.renderChip(y))}
              </div>`:o`<div class="type-line">
                  <span class="type-label">${l.label}</span>
                  ${l.qualifier?o`<span class="type-qualifier" title=${l.qualifier}
                          >${l.qualifier}</span
                        >`:c}
                  ${v?o`<span class="card-subtitle" title="${v}">${v}</span>`:c}
                </div>
                ${p?o`<div class="needs-row">
                        <span class="needs-badge"
                          >${bs()}<span class="needs-text">Needs you</span></span
                        >
                        <span class="needs-reason" title="${p.text}">${p.text}</span>
                      </div>`:c}
                ${this.renderChangesetDetails(e)}
                ${e.meta.length&&!e.changeset?.drafts.length?o`<div class="meta-lines">
                        ${e.meta.slice(0,4).map(y=>o`<div class="meta-line">${y}</div>`)}
                      </div>`:c}`}
        ${d?c:o`<div class="card-footer">
                ${e.chips.map(y=>this.renderChip(y))}
                ${p?.reason==="approve-plan"?o`<div class="gate-actions">
                        <button
                          class="approve-btn"
                          @click=${y=>{y.stopPropagation(),this.send({type:"run-control",action:"approve",runId:e.id})}}
                        >
                          Approve plan
                        </button>
                      </div>`:p?.reason==="failed"?o`<div class="gate-actions">
                          <button
                            class="retry-btn"
                            @click=${y=>{y.stopPropagation(),this.send({type:"run-control",action:"retry",runId:e.id})}}
                          >
                            Retry
                          </button>
                        </div>`:c}
                ${e.gate?o`<div class="gate-actions">
                        <button
                          class="promote-btn"
                          aria-disabled=${e.gate.disabledReason?"true":c}
                          @click=${y=>{y.stopPropagation(),!e.gate?.disabledReason&&this.send({type:"promote",changesetId:e.gate?.changesetId,draftId:e.gate?.draftId})}}
                        >
                          ${e.kind==="changeset"?`Promote all ${e.gate.drafts}`:"Promote"}
                        </button>
                        <button
                          class="discard-btn"
                          aria-disabled=${e.gate.disabledReason?"true":c}
                          @click=${y=>{y.stopPropagation(),!e.gate?.disabledReason&&this.send({type:"discard",changesetId:e.gate?.changesetId,draftId:e.gate?.draftId})}}
                        >
                          Discard
                        </button>
                        ${e.kind==="changeset"?o`<button
                                class="review-btn"
                                @click=${y=>{y.stopPropagation(),this.send({type:"open-node",nodeId:e.id})}}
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
      `;if(!this.view||!this.layout||!this.focus)return o`<div class="status-message" role="status">Loading thread…</div>`;if(this.view.nodes.length===0)return o`<div class="status-message empty" role="status">No events in this thread.</div>`;let e=Rs(this.viewport.zoom),t=new Map(this.view.nodes.map(i=>[i.id,i])),s=this.layout.nodes.filter(i=>!i.hidden);return o`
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
          ${ee({"--zoom":String(this.viewport.zoom)})}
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
              ${ee({transform:`translateX(${this.viewport.x}px)`})}
            >
              ${this.layout.columnHeaders.map(i=>o`<div
                    class="column-header"
                    role="heading"
                    aria-level="2"
                    aria-label=${i.label}
                    ${ee({left:`${i.x*this.viewport.zoom}px`})}
                  >
                    ${e?i.label.split("\xB7")[0].trim():i.label}
                  </div>`)}
            </div>
          </div>

          <div
            class="transformed-viewport"
            ${ee({transform:`translate(${this.viewport.x}px, ${this.viewport.y}px) scale(${this.viewport.zoom})`})}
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
              ${this.layout.wires.map(i=>{let a=i.from===this.selectedNodeId||i.to===this.selectedNodeId||i.from===this.hoveredNodeId||i.to===this.hoveredNodeId;return W`<path
                  d="${i.path}"
                  class="wire ${i.style} ${a?"emphasised":""}"
                  marker-end="url(#${a?"wire-head-emphasised":"wire-head"})"
                />`})}
            </svg>

            ${this.layout.lanes.filter(i=>i.index>0).map(i=>o`
                  <div
                    class="lane-divider"
                    aria-hidden="true"
                    ${ee({top:`${i.y-6}px`,width:`${this.layout.bounds.width}px`})}
                  ></div>
                  <div
                    class="lane-caption"
                    aria-hidden="true"
                    ${ee({top:`${i.y-24}px`,left:`${32}px`})}
                  >
                    follow-up${i.title?o` · ${i.title}`:c}
                  </div>
                `)}
            ${s.map(i=>{let a=t.get(i.id);return a?this.renderCard(a,i,e):c})}
          </div>
          ${this.renderScrollbars()}
        </div>
      </div>
    `}};u([b({attribute:!1})],G.prototype,"view",2),u([b({attribute:!1})],G.prototype,"layout",2),u([b({attribute:!1})],G.prototype,"focus",2),u([b({attribute:!1})],G.prototype,"error",2),u([b({attribute:!1})],G.prototype,"clock",2),u([h()],G.prototype,"focusedNodeId",2),u([h()],G.prototype,"selectedNodeId",2),u([h()],G.prototype,"hoveredNodeId",2),u([h()],G.prototype,"viewport",2),u([h()],G.prototype,"isPanning",2),u([h()],G.prototype,"areaSize",2);customElements.get("escurel-thread-canvas")||customElements.define("escurel-thread-canvas",G);var _r=class extends w{constructor(){super(...arguments);this.onWikilink=e=>{e.stopPropagation(),this.emit({type:"open-wikilink",wikilink:e.detail})}}static{this.properties={state:{attribute:!1}}}static{this.styles=[I,xe,$`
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
    `]}emit(e){this.dispatchEvent(new CustomEvent("escurel-message",{detail:e,bubbles:!0,composed:!0}))}connectedCallback(){super.connectedCallback(),this.addEventListener("escurel-wikilink",this.onWikilink)}disconnectedCallback(){this.removeEventListener("escurel-wikilink",this.onWikilink),super.disconnectedCallback()}send(e){let t=e.querySelector("textarea"),s=t.value.trim();!s||!this.state?.canSend||(this.emit({type:"send",text:s}),t.value="")}onKeydown(e){e.key!=="Enter"||e.shiftKey||e.isComposing||(e.preventDefault(),this.send(e.currentTarget.form))}row(e){switch(e.kind){case"user":return o`<div class="msg user" role="article" aria-label="Your question">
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
          <div class="text md">${Z(e.text)}</div>
          ${e.runId||e.drafts.length?this.rowActions(e):c}
        </div>`}case"pending":return o`<div class="pending" role="status" aria-busy="true">${e.text}</div>`;case"notice":return o`<div class="notice" role="status">${e.text}</div>`}}rowActions(e){return o`<div class="row-actions">
      ${e.drafts.map((t,s)=>o`<button
            type="button"
            class="review"
            title="Open the proposed change to approve or discard it"
            @click=${()=>this.emit({type:"review-draft",key:e.key,index:s})}
          >
            Review change ${s+1}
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
    `:o`<div class="status" role="status">Loading…</div>`}};customElements.define("escurel-chat",_r);var Rr=50;function Xo(n){let r=/^---\r?\n([\s\S]*?)\r?\n---\r?\n?([\s\S]*)$/.exec(n);if(!r)return{entries:[],body:n};let e=r[1]??"",t=r[2]??"",s=[];for(let i of e.split(/\r?\n/)){let a=i.trim();if(!a||a.startsWith("#"))continue;let l=a.indexOf(":");l<=0||s.push({key:a.slice(0,l).trim(),value:a.slice(l+1).trim().replace(/^["']|["']$/g,"")})}return{entries:s,body:t}}function Zo(n){let r=new Set,e=[],t=s=>{for(let i of s)if(i.t==="wikilink")r.add(`[[${i.target}]]`);else if(i.t==="link"){let a=i.c.map(l=>"v"in l?l.v:"").join("");Rt(a,i.href)&&e.push(`Link label "${a}" differs from destination host ${tt(i.href)}`)}else"c"in i&&Array.isArray(i.c)&&t(i.c)};for(let s of St(n))if("c"in s&&Array.isArray(s.c))if(s.t==="quote")for(let i of s.c)"c"in i&&Array.isArray(i.c)&&t(i.c);else t(s.c);else if(s.t==="ul"||s.t==="ol")for(let i of s.items)t(i);else s.t==="table"&&(s.head.forEach(t),s.rows.forEach(i=>i.forEach(t)));return{wikilinks:[...r],linkWarnings:e}}function Jo(n){return Number.isFinite(n)?new Date(n).toISOString().replace(".000Z","Z"):"unknown"}function ea(){let n=Date.now();return{since:new Date(n-30*864e5).toISOString(),until:new Date(n).toISOString()}}var A=class extends w{constructor(){super(...arguments);this.activeTab="markdown";this.markdownSource="";this.initialQueryRef="";this.loading=!1;this.resolvedLinks={};this.tools=[];this.toolProfile="all";this.agents=[];this.runtimes=[];this.credentials=[];this.endpoints=[];this.endpointProbes=[];this.bindingProbes=[];this.packs=[];this.queryRef="";this.queryParamsText="{}";this.probingEndpoints=!1;this.probingBindings=!1;this.runningQuery=!1;this.webhookConfigured=!1;this.webhookDeliveries=[];this.loadedTabs=new Set}static{this.styles=[I,xe,$`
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
    `]}willUpdate(e){e.has("defaultToolProfile")&&(this.toolProfile=this.defaultToolProfile??"all"),e.has("initialQueryRef")&&this.initialQueryRef&&this.queryRef!==this.initialQueryRef&&(this.queryRef=this.initialQueryRef),e.has("transport")&&this.transport&&(this.toolProfile=this.defaultToolProfile??"all")}updated(e){e.has("transport")&&this.transport?(this.loadedTabs.clear(),queueMicrotask(()=>void this.bootstrap())):e.has("activeTab")&&this.transport&&queueMicrotask(()=>void this.loadTab(this.activeTab))}async bootstrap(){if(this.transport){this.loading=!0,this.error=void 0;try{this.caps=await ln(this.transport),await this.loadTab(this.activeTab)}catch(e){this.error=e instanceof Error?e.message:String(e)}finally{this.loading=!1}}}async loadTab(e,t=!1){if(this.transport&&!(!t&&this.loadedTabs.has(e))){this.error=void 0;try{if(e==="tools")this.tools=this.transport.listToolDescriptors?await this.transport.listToolDescriptors():(await this.transport.listTools()).map(s=>({name:s})),this.loadedTabs.add(e);else if(e==="agents"&&this.caps?.hasAgents){if(this.agents=this.transport.listAgents?await this.transport.listAgents():[],this.caps.isAdmin&&this.transport.usageReport)try{this.agentUsage=await this.transport.usageReport({group_by:["agent"],...ea()}),this.agentUsageNotice=void 0}catch(s){this.agentUsage=void 0,this.agentUsageNotice=s instanceof Error?s.message:"Run metrics require admin access."}else this.agentUsage=void 0,this.agentUsageNotice="30d run and cost metrics require an admin sign-in.";this.loadedTabs.add(e)}else if(e==="runtimes"&&this.caps?.hasRuntimes){let s=this.transport.listRuntimes?await this.transport.listRuntimes():{runtimes:[]};this.runtimes=s.runtimes??[],this.loadedTabs.add(e)}else if(e==="backends"&&this.caps?.hasBackends){let[s,i,a]=await Promise.all([this.transport.listCredentials?.().catch(()=>({credentials:[]})),this.transport.listEndpoints?.().catch(()=>({endpoints:[]})),this.transport.listPacks?.().catch(()=>({packs:[]}))]);this.credentials=s?.credentials??[],this.endpoints=i?.endpoints??[],this.packs=a?.packs??[],this.loadedTabs.add(e)}else if(e==="webhooks"&&this.caps?.hasWebhooks){let s=await this.transport.listWebhookDeliveries?.(100);this.webhookConfigured=!!s?.configured,this.webhookDeliveries=s?.deliveries??[],this.loadedTabs.add(e)}}catch(s){this.error=s instanceof Error?s.message:String(s)}}}selectTab(e){this.activeTab=e}async validateWikilinks(e){if(!this.transport||!e.length)return;let t={...this.resolvedLinks};await Promise.all(e.map(async s=>{try{let i=await this.transport.resolve(s);t[s]=i.exists?"valid":"missing"}catch{t[s]="unchecked"}})),this.resolvedLinks=t}async runEndpointProbe(){if(this.transport?.validateEndpoints){this.probingEndpoints=!0;try{let e=await this.transport.validateEndpoints();this.endpointProbes=e.endpoints??[]}catch(e){this.error=e instanceof Error?e.message:String(e)}finally{this.probingEndpoints=!1}}}async runBindingProbe(){if(this.transport?.validateBindings){this.probingBindings=!0;try{let e=await this.transport.validateBindings();this.bindingProbes=e.bindings??[]}catch(e){this.error=e instanceof Error?e.message:String(e)}finally{this.probingBindings=!1}}}async runQueryInstance(){if(this.transport?.queryInstance){this.runningQuery=!0,this.queryError=void 0;try{let e=this.queryParamsText.trim()?JSON.parse(this.queryParamsText):{};if(!e||typeof e!="object"||Array.isArray(e))throw new Error("Parameters must be a JSON object.");let t={};for(let[s,i]of Object.entries(e))typeof i=="string"||typeof i=="number"||typeof i=="boolean"?t[s]=i:t[s]=JSON.stringify(i);this.queryResult=await this.transport.queryInstance({ref:this.queryRef.trim(),params:t})}catch(e){this.queryError=e instanceof Error?e.message:String(e)}finally{this.runningQuery=!1}}}visibleTabs(){let e=[{id:"markdown",label:"Markdown"},{id:"tools",label:"Tools"}];return this.caps?.hasAgents&&e.push({id:"agents",label:"Agents"}),this.caps?.hasRuntimes&&e.push({id:"runtimes",label:"Runtimes"}),this.caps?.hasBackends&&e.push({id:"backends",label:"Backends & Packs"}),this.caps?.hasWebhooks&&e.push({id:"webhooks",label:"Webhooks & Shadow"}),e}renderMarkdownTab(){let{entries:e,body:t}=Xo(this.markdownSource),{wikilinks:s,linkWarnings:i}=Zo(t);return o`
      <div class="grid-two">
        <div class="card">
          <h2>
            <span>Markdown Inspector</span>
            <button
              type="button"
              class="action secondary"
              data-action="validate-links"
              @click=${()=>void this.validateWikilinks(s)}
            >
              Validate wikilinks (${s.length})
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
            <h3>Wikilinks (${s.length})</h3>
            ${s.length?o`<div class="badge-row">
                  ${s.map(a=>{let l=this.resolvedLinks[a]??"unchecked";return o`<span class="badge mono ${l==="valid"?"ok":l==="missing"?"bad":""}">${a} · ${l}</span>`})}
                </div>`:o`<div class="muted">No wikilinks found.</div>`}
            ${i.map(a=>o`<div class="error-box">${a}</div>`)}
          </div>
          <div class="card">
            <h3>Preview</h3>
            <div class="preview-box md">${Z(t)}</div>
          </div>
        </div>
      </div>
    `}renderToolsTab(){let e=st(this.tools,"personal"),t=st(this.tools,"knowledge"),s=st(this.tools,this.toolProfile),i=s.filter(p=>(p.scope??"agent")!=="admin"),a=s.filter(p=>p.scope==="admin"),l=(p,f)=>o`
      <div class="card">
        <h2>
          <span>${p}</span>
          <span class="badge">${f.length}</span>
        </h2>
        ${f.length?o`<div class="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th>Tool</th>
                    <th>Safety Badges</th>
                    <th>Description</th>
                  </tr>
                </thead>
                <tbody>
                  ${f.map(g=>o`
                    <tr>
                      <td class="mono">${g.name}</td>
                      <td>
                        <div class="badge-row">
                          <span class="badge ${g.scope==="admin"?"admin":"accent"}"
                            >${g.scope??"agent"}</span
                          >
                          ${g.annotations?.readOnlyHint?o`<span class="badge ok">read-only</span>`:c}
                          ${g.annotations?.destructiveHint?o`<span class="badge bad">destructive</span>`:c}
                          ${g.annotations?.idempotentHint?o`<span class="badge">idempotent</span>`:c}
                          ${g._meta?.ui?.resourceUri?o`<span class="badge accent">mcp-app</span>`:c}
                        </div>
                      </td>
                      <td class="muted">${g.description??""}</td>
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
      ${l("Agent Scope Tools",i)}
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
                  ${this.agents.map(t=>{let s=String(t.frontmatter.id??t.page_id),i=String(t.frontmatter.harness??"default"),a=String(t.frontmatter.model??""),l=Array.isArray(t.frontmatter.skills)?t.frontmatter.skills.map(String).join(", "):"",d=e.get(`agent:${s}`);return o`
                      <tr>
                        <td class="mono">${s}</td>
                        <td>${[i,a].filter(Boolean).join(" \xB7 ")}</td>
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
                            ${e.harnesses.map(s=>o`<span class="badge ${s.available===!1?"bad":""}"
                                >${s.name}${s.version?` ${s.version}`:""}${s.available===!1?" (unavailable)":""}</span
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
    `}renderBackendsTab(){let e=new Map(this.endpointProbes.map(a=>[a.name,a])),t=this.queryResult?.rows??[],s=t.slice(0,Rr),i=this.queryResult?.schema?.map(a=>a.name)??(s[0]?Object.keys(s[0]):[]);return o`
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
        <h3><span>Query Instance Runner</span><span class="badge">max ${Rr} rows</span></h3>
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
                    ${i.map(a=>o`<th class="mono">${a}</th>`)}
                  </tr>
                </thead>
                <tbody>
                  ${s.map(a=>o`<tr>
                      ${i.map(l=>o`<td class="mono">${String(a[l]??"")}</td>`)}
                    </tr>`)}
                </tbody>
              </table>
              ${t.length>Rr||this.queryResult.truncated?o`<div class="muted">
                    Showing ${s.length} of ${t.length} rows (truncated for display).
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
                      <td class="mono muted">${Jo(e.at_ms)}</td>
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
    `}render(){let e=this.visibleTabs(),t=e.some(s=>s.id===this.activeTab)?this.activeTab:"markdown";return o`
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
        ${e.map(s=>o`<button
            type="button"
            role="tab"
            class="tab"
            data-tab=${s.id}
            aria-selected=${t===s.id?"true":"false"}
            @click=${()=>this.selectTab(s.id)}
          >
            ${s.label}
          </button>`)}
      </nav>
      <main class="shell-body">
        ${this.error?o`<div class="error-box">${this.error}</div>`:c}
        ${this.loading&&!this.caps?o`<div class="empty">Loading capabilities…</div>`:t==="markdown"?this.renderMarkdownTab():t==="tools"?this.renderToolsTab():t==="agents"?this.renderAgentsTab():t==="runtimes"?this.renderRuntimesTab():t==="backends"?this.renderBackendsTab():this.renderWebhooksTab()}
      </main>
    `}};u([b({attribute:!1})],A.prototype,"transport",2),u([b({type:String})],A.prototype,"activeTab",2),u([b({type:String})],A.prototype,"markdownSource",2),u([b({type:String})],A.prototype,"initialQueryRef",2),u([b({type:String})],A.prototype,"defaultToolProfile",2),u([h()],A.prototype,"caps",2),u([h()],A.prototype,"loading",2),u([h()],A.prototype,"error",2),u([h()],A.prototype,"resolvedLinks",2),u([h()],A.prototype,"tools",2),u([h()],A.prototype,"toolProfile",2),u([h()],A.prototype,"agents",2),u([h()],A.prototype,"agentUsage",2),u([h()],A.prototype,"agentUsageNotice",2),u([h()],A.prototype,"runtimes",2),u([h()],A.prototype,"credentials",2),u([h()],A.prototype,"endpoints",2),u([h()],A.prototype,"endpointProbes",2),u([h()],A.prototype,"bindingProbes",2),u([h()],A.prototype,"packs",2),u([h()],A.prototype,"queryRef",2),u([h()],A.prototype,"queryParamsText",2),u([h()],A.prototype,"queryResult",2),u([h()],A.prototype,"queryError",2),u([h()],A.prototype,"probingEndpoints",2),u([h()],A.prototype,"probingBindings",2),u([h()],A.prototype,"runningQuery",2),u([h()],A.prototype,"webhookConfigured",2),u([h()],A.prototype,"webhookDeliveries",2);customElements.get("escurel-inspector-shell")||customElements.define("escurel-inspector-shell",A);function Nt(n){try{let r=JSON.parse(n.body??"{}");return r!==null&&typeof r=="object"&&!Array.isArray(r)?r:{}}catch{return{}}}function O(n){return typeof n=="string"?k(n,400):void 0}function Tr(n){return typeof n=="string"?ce(n,2e3):void 0}function U(n){return typeof n=="number"&&Number.isFinite(n)?n:void 0}function Sr(n){if(!Array.isArray(n))return;let r=new Set(["pending","in_progress","completed","blocked"]),e=n.flatMap(t=>{if(t===null||typeof t!="object")return[];let s=t;return typeof s.step!="string"||!r.has(s.status)?[]:[{step:k(s.step,300),status:s.status}]});return e.length?e:void 0}function ta(n){if(n===null||typeof n!="object")return;let r=n,e=U(r.input_tokens),t=U(r.output_tokens);if(e===void 0&&t===void 0)return;let s=U(r.cost_usd),i=O(r.model);return{inputTokens:e??0,outputTokens:t??0,...s!==void 0?{costUsd:s}:{},...i?{model:i}:{}}}function ra(n){if(n===null||typeof n!="object")return;let r=n;if(!(typeof r.sha256!="string"||!r.sha256))return{records:U(r.records)??0,bytes:U(r.bytes)??0}}function Cr(n,r){let e=n.find(s=>s.label_skill==="escurel:run"&&s.title==="run-finished");return(O(e?Nt(e).status:void 0)??O(r)??"running").trim().toLowerCase()}function na(n){for(let r of n){let e=r.provenance?.runner;if(e&&typeof e=="object"){let t=O(e.harness);if(t)return t}}}function Es(n,r){let e,t=Number.NEGATIVE_INFINITY,s=-1,i={},a=[],l=new Map;for(let[T,L]of r.entries()){if(L.label_skill!=="escurel:run")continue;let B=Nt(L);if(L.title==="run-inject"){let N=U(B.n);if(N!==void 0&&typeof B.text=="string"&&!l.has(N)){let E=O(B.requested_by),j=Y(L.at);l.set(N,{n:N,text:ce(B.text,8192),...E?{requestedBy:E}:{},...j?{at:j}:{}})}}else if(L.title==="run-attempt"){let N=U(B.attempt);N!==void 0&&a.push({n:N,startedAt:Y(B.started_at),endedAt:Y(B.ended_at),outcome:typeof B.outcome=="string"&&B.outcome.length>0?Jr(B.outcome,80):"unknown",error:Tr(B.error)})}else if(L.title==="run-progress"){let N=Sr(B.plan),E=Q(L.at)?.getTime()??Number.NEGATIVE_INFINITY;N&&(E>t||E===t&&T>s)&&(e=N,t=E,s=T)}else L.title==="run-finished"&&(i=B)}a.sort((T,L)=>T.n-L.n);let d=ta(i.usage),p=ra(i.transcript),f=Cr(r,n?.state),g=["failed","dead_letter"].includes(f)&&[...new Set([O(i.reason),O(i.error),a.at(-1)?.error].map(T=>T?.trim()??"").filter(Boolean))].join(" \u2014 ")||void 0,v=r.filter(T=>T.label_skill==="escurel:run").map(T=>T.provenance?.runner?.skill_revision).find(T=>T&&typeof T=="object"),m=O(v?.page_id),y=O(v?.sha256),F=m&&y&&/^[a-f0-9]{64}$/.test(y)?{pageId:m,sha256:y,...v?.hash_kind==="stored_markdown"||v?.hash_kind==="effective_skill"?{hashKind:v.hash_kind}:{},...O(v?.version)?{version:O(v?.version)}:{}}:void 0;return{...F?{skillRevision:F}:{},runId:n?.id??r.find(T=>T.label_skill==="escurel:run"&&T.run_id!==null)?.run_id??"",status:f,tone:["failed","dead_letter","cancelled"].includes(f)?"failed":["running","processed","planned"].includes(f)?"run":"neutral",harness:O(n?.harness)??O(i.harness)??na(r),model:O(n?.model)??O(i.model),autonomy:O(n?.autonomy)??O(i.autonomy),targetPageId:O(n?.target_page_id)??O(i.target_page_id),traceId:O(n?.trace_id)??O(i.trace_id),producedPageId:O(i.produced_instance),startedAt:Y(n?.started_at)??Y(i.started_at),finishedAt:Y(n?.finished_at)??Y(i.finished_at),depth:U(n?.depth)??U(i.depth),attempts:a,maxAttempts:U(n?.max_attempts)??U(i.max_attempts),plan:Sr(i.plan)??e??Sr(n?.plan)??[],summary:Tr(n?.summary)??Tr(i.summary),...g?{failure:g}:{},toolCallCount:U(n?.tool_calls)??U(i.tool_calls),calls:[],nextAfter:null,...d?{usage:d}:{},...p?{transcript:p}:{},injections:[...l.values()].sort((T,L)=>T.n-L.n)}}var sa=2200;function ia(n){let r=s=>typeof s=="string"&&s!==""?ce(s,sa):void 0,e=r(n.args_summary),t=r(n.result_summary);return{...e!==void 0?{argsSummary:e}:{},...t!==void 0?{resultSummary:t}:{}}}function oa(n){return{seq:n.seq,tool:k(String(n.tool??""),120),status:k(String(n.status??""),60),errorCode:n.error_code==null?n.error_code:k(String(n.error_code),80),durationMs:U(n.duration_ms)??0,bytes:{request:U(n.request_bytes)??0,response:U(n.response_bytes)??0},at:Y(n.at)??n.at,...ia(n),...aa(n)}}function Ir(n,r){let e=n.calls.reduce((i,a)=>Math.max(i,a.seq),0),t=new Map(n.calls.map(i=>[i.seq,i]));for(let i of r.calls)t.set(i.seq,oa(i));let s=r.calls.reduce((i,a)=>Math.max(i,a.seq),0);return{...n,calls:[...t.values()].sort((i,a)=>i.seq-a.seq),nextAfter:r.calls.length===0&&r.next_after===null?null:s>=e?r.next_after:n.nextAfter}}function aa(n){let r=n.output;return!r||!["committed","proposed","discarded","unconfirmed"].includes(r.disposition)?{}:{output:{disposition:r.disposition,...typeof r.branch=="string"?{branch:k(r.branch,400)}:{},...typeof r.base_page_id=="string"?{basePageId:k(r.base_page_id,2048)}:{},...r.current_unavailable===!0?{currentUnavailable:!0}:{},...typeof r.page_id=="string"?{pageId:k(r.page_id,2048)}:{},...typeof r.version=="string"?{version:k(r.version,400)}:{},...typeof r.draft_id=="string"?{draftId:k(r.draft_id,400)}:{}}}}var da=new Set(["run-started","run-finished","run-planned","run-failed","run-cancelled","run-dead-letter","run-progress","run-heartbeat","run-attempt","run-inject"]);function Er(n){return n.length>6?n.slice(-6):n}function la(n){return n.label_skill==="escurel:run"}function Fs(n,r){for(let e of n){if(la(e))continue;let t=(e.title??"").trim();if(t&&!da.has(t.toLowerCase())&&t!==r)return t}for(let e of n){let t=e.provenance?.runner;if(typeof t?.skill=="string"&&t.skill.trim()&&!t.skill.startsWith("escurel:"))return t.skill.trim();let s=e.provenance?.manual;if(typeof s?.skill=="string"&&s.skill.trim()&&!s.skill.startsWith("escurel:"))return s.skill.trim()}for(let e of n)if(e.label_skill&&!e.label_skill.startsWith("escurel:"))return e.label_skill;return"Run"}function As(n){let r=new Map,e=[];for(let t of n){let s=typeof t.run_id=="string"&&t.run_id.trim()?t.run_id.trim():void 0;if(!s)continue;let i=r.get(s);i?i.push(t):(r.set(s,[t]),e.push(s))}return e.map(t=>{let s=r.get(t),i=s[0];return{runId:t,shortId:Er(t),title:Fs(s,t),status:se(Cr(s)),...i.at?{at:i.at}:{}}})}var ca=new Set(["tool_call","tool_result","message","error","command"]);function pa(n){return typeof n=="string"&&ca.has(n)?n:"message"}function ua(n){let r=atob(n),e=Uint8Array.from(r,t=>t.charCodeAt(0));return new TextDecoder("utf-8").decode(e)}function ha(n){let r=n.split(/\r?\n/).filter(t=>t.trim().length>0),e;return r.map((t,s)=>{let i={};try{let f=JSON.parse(t);f&&typeof f=="object"&&!Array.isArray(f)&&(i=f)}catch{return{i:s,kind:"message",attempt:1,summary:t.slice(0,200)}}let a=typeof i.at_ms=="number"?i.at_ms:void 0;a!==void 0&&e===void 0&&(e=a);let l=a!==void 0&&e!==void 0?Math.max(0,a-e):void 0,d=typeof i.name=="string"?i.name:typeof i.tool=="string"?i.tool:void 0,p=typeof i.summary=="string"?i.summary:typeof i.text=="string"?i.text:t.slice(0,200);return{i:s,kind:pa(i.kind),attempt:typeof i.attempt=="number"&&i.attempt>=1?i.attempt:1,...d?{name:d}:{},...typeof i.digest=="string"?{digest:i.digest}:{},summary:p,...l!==void 0?{offsetMs:l}:{}}})}function Ps(n,r){return r==="failed"||r==="dead_letter"||r==="error"?"failed":n==="run"?"run":n==="event"?"event":"neutral"}function ga(n){switch(n.trim().toLowerCase()){case"running":return[{action:"cancel",label:"Cancel run",hint:"Stops the run. Work already done is kept.",enabled:!0}];case"planned":return[{action:"approve",label:"Approve plan",hint:"Runs the plan the agent wrote.",enabled:!0}];case"failed":return[{action:"retry",label:"Retry",hint:"Starts a new run. This attempt stays in history.",enabled:!0}];case"dead_letter":return[{action:"retry",label:"Retry",hint:"Starts a new run. This attempt stays in history.",enabled:!0},{action:"requeue",label:"Requeue",hint:"Puts the original event back in the queue.",enabled:!0}];case"cancelled":return[{action:"retry",label:"Retry",hint:"Starts a new run. This attempt stays in history.",enabled:!0}];default:return[]}}function fa(n){for(let r of n){let e=r.provenance?.manual;if(typeof e?.harness=="string"&&e.harness.trim())return e.harness.trim()}}function ma(n,r){if(typeof n?.skill=="string"&&n.skill.trim()&&!n.skill.startsWith("escurel:"))return n.skill.trim();for(let e of r){let t=e.provenance?.runner;if(typeof t?.skill=="string"&&t.skill.trim()&&!t.skill.startsWith("escurel:"))return t.skill.trim()}for(let e of r)if(e.label_skill&&!e.label_skill.startsWith("escurel:"))return e.label_skill}function va(n,r,e,t=[]){let s=e.find(v=>v.id===n&&v.type==="run"),i=Es(s,r),a=ma(s,r),l=i.harness??fa(r),d=pe(t),p=en({status:i.status,harness:l,heldBy:d.harnesses.length?{harnesses:d.harnesses}:void 0}),f=i.startedAt??Y(r.find(v=>v.title==="run-started")?.at)??Y(s?.at)??i.attempts[0]?.startedAt,g=i.finishedAt??Y(r.find(v=>v.title==="run-finished")?.at);return{...i,runId:n,...a?{skill:a}:{},...l?{harness:l}:{},...f?{startedAt:f}:{},...g?{finishedAt:g}:{},controls:ga(i.status),...p?{steer:p}:{}}}function Ms(n){return n==="run"?"run":n==="changeset"?"changeset":n==="draft"?"draft":"event"}function ba(n,r,e){return n==="run"?{open:"run",runId:r.id}:n==="draft"?{open:"review",draftId:r.id}:n==="changeset"?{open:"review",changesetId:r.id}:{open:"thread",rootEventId:e}}var Ls={event:"Event",run:"Run",changeset:"Changeset",draft:"Draft"};function xa(n,r,e,t){return typeof r.title=="string"&&r.title.trim()?r.title:n==="run"?`${e??"Run"} \xB7 ${Er(r.id)}`:t?z(t):n==="event"?r.id:`${Ls[n]} \xB7 ${Er(r.id)}`}function ya(n,r,e=new Set){let t=new Map;for(let x of r)t.set(x.id,x);let s=new Map;for(let x of r){let R=x.parent&&t.has(x.parent)?x.parent:null;if(R){let C=s.get(R)??[];C.push(x.id),s.set(R,C)}}let i=new Map,a=(x,R=new Set)=>{if(i.has(x))return i.get(x);if(R.has(x))return 0;R.add(x);let C=t.get(x)?.parent,H=C&&t.has(C)?a(C,R)+1:0;return i.set(x,H),H},l=x=>{let R=new Set([x]),C=t.get(x)?.parent;for(;C&&t.has(C)&&!R.has(C);){if(e.has(C))return!0;R.add(C),C=t.get(C)?.parent}return!1},d=x=>{let R=t.get(x);if(!R||Ms(R.type)!=="run")return;let C=(R.state??"").toLowerCase();if(C==="running")return"claimed";if(["processed","done","succeeded","failed","dead_letter","cancelled"].includes(C))return"processed"},p=r.map(x=>{let R=Ms(x.type),C=x.parent&&t.has(x.parent)?x.parent:null,H=s.get(x.id)??[],V=typeof x.skill=="string"?x.skill:void 0,q=[x.produced_instance,x.instance_page_id,x.target_page_id].find(He=>typeof He=="string"&&He.trim()!==""),ae=xa(R,x,V,q),re=[];V&&!ae.startsWith(V)&&re.push(V);let Ne=J(x.at??x.started_at??x.created_at);Ne&&re.push(Ne);let de=x.state??null;if(R==="event"&&(!de||["inbox","waiting","queued"].includes(de.toLowerCase()))){let He=H.map(d).filter(Ns=>!!Ns);He.includes("processed")?de="processed":He.includes("claimed")&&(de="claimed")}return{id:x.id,kind:R,parent:C,children:H,state:de,tone:Ps(R,de),title:ae,meta:re,...V?{skill:V}:{},...q?{pageId:q}:{},...R==="run"?{runId:x.id}:{},chips:de?[{text:se(de),tone:Ps(R,de)}]:[],target:ba(R,x,n),collapsible:H.length>0}}),f=new Map;for(let x of p){let R=a(x.id),C=f.get(R)??[];C.push(x),f.set(R,C)}let g=[...f.keys()].sort((x,R)=>x-R),v=220,m=48,y=96,F=24,T=32,L=48,B=[],N=new Map,E=[],j=L+y;for(let x of g){let R=f.get(x)??[],C=T+x*(v+m),H=[...new Set(R.map(q=>Ls[q.kind]))].join(" / ");R.some(q=>!l(q.id))&&E.push({label:H,x:C});let V=0;R.forEach(q=>{let ae=l(q.id),re=L+V*(y+F);ae||(V+=1);let Ne={id:q.id,column:x,x:C,y:re,width:v,height:y,hidden:ae};B.push(Ne),N.set(q.id,Ne),!ae&&re+y>j&&(j=re+y)})}let me=[];for(let x of p){if(!x.parent)continue;let R=N.get(x.parent),C=N.get(x.id);if(!R||!C||C.hidden)continue;let H=R.x+R.width,V=R.y+R.height/2,q=C.x,ae=C.y+C.height/2,re=(H+q)/2;me.push({from:R.id,to:C.id,path:`M ${H} ${V} C ${re} ${V}, ${re} ${ae}, ${q} ${ae}`,style:x.kind==="draft"?"promoted":"solid"})}let rt={};for(let x of p){let R=a(x.id),C=f.get(R)??[],H=C.findIndex(q=>q.id===x.id),V={};x.parent&&(V.back=x.parent),x.children[0]&&!e.has(x.id)&&(V.next=x.children[0]),H>0&&C[H-1]&&(V.up=C[H-1].id),H>=0&&H+1<C.length&&C[H+1]&&(V.down=C[H+1].id),rt[x.id]=V}let S=Math.max(420,T*2+g.length*v+Math.max(0,g.length-1)*m),nt=B[0]?.id??n,Ht={rootEventId:n,nodes:p,columns:E.map(x=>x.label),loadingMore:!1},Os={nodes:B,wires:me,bounds:{width:S,height:Math.max(220,j+32)},columnHeaders:E,lanes:[{index:0,y:L,height:Math.max(y,j-L)}]};return{view:Ht,layout:Os,focus:{first:nt,steps:rt}}}var P=class extends w{constructor(){super(...arguments);this.initialRunId="";this.hideHeader=!1;this.recentRuns=[];this.runFilter="";this.runnerPaused=!1;this.subTab="detail";this.loading=!1;this.discovered=!1;this.runIdInput="";this.runtimes=[];this.skills=[];this.triggerOpen=!1;this.runnerActionPending=!1;this.loadGeneration=0;this.refreshing=!1;this.collapsed=new Set}static{this.styles=[I,$`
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
    `]}willUpdate(e){e.has("initialRunId")&&this.initialRunId&&this.runIdInput!==this.initialRunId&&(this.runIdInput=this.initialRunId)}updated(e){this.transport&&(e.has("transport")||e.has("initialRunId"))&&(this.initialRunId?queueMicrotask(()=>void this.loadRun(this.initialRunId)):e.has("transport")&&queueMicrotask(()=>void this.discoverRuns()))}reportError(e){this.error=e}async fetchRecentEvents(){let e={events:[],has_more:!1},t=this.transport?.listEvents?await this.transport.listEvents({label_skill:"escurel:run",newest_first:!0,limit:25}).catch(()=>e):e;return t.events?.length||!this.transport?.listInbox?t.events??[]:(await this.transport.listInbox({limit:25}).catch(()=>e)).events??[]}async refreshLive(){if(!this.transport||this.loading||this.refreshing)return;let e=this.runView?.runId;if(!e){this.recentRuns.length===0&&!this.runIdInput.trim()&&await this.discoverRuns();return}this.refreshing=!0;try{let t=await this.fetchRecentEvents();t.length&&(this.recentRuns=As(t)),await this.loadRun(e,{inPlace:!0})}finally{this.refreshing=!1}}async discoverRuns(){if(this.transport){this.loading=!0,this.error=void 0;try{let[e,t]=await Promise.all([this.transport.listRuntimes?this.transport.listRuntimes().catch(()=>({runtimes:[]})):Promise.resolve({runtimes:[]}),this.transport.listSkills().catch(()=>[])]);this.runtimes=e.runtimes??[],this.skills=t,this.recentRuns=As(await this.fetchRecentEvents()),this.discovered=!0;let s=this.recentRuns[0]?.runId;s?(this.runIdInput=s,await this.loadRun(s)):(this.runView=void 0,this.threadView=void 0,this.threadLayout=void 0,this.threadFocus=void 0,this.transcript=void 0,this.cachedTranscript=void 0)}catch(e){this.error=e instanceof Error?e.message:String(e),this.discovered=!0}finally{this.loading=!1}}}async fetchTranscriptState(e){if(!this.transport?.fetchRunTranscript)return{status:"absent",message:"Transcripts are not exposed by this server."};try{let t=await this.transport.fetchRunTranscript(e);if(t?.blob?.bytes_base64){let s=ua(t.blob.bytes_base64);return{status:"ready",records:ha(s)}}return{status:"absent",message:"No transcript stored for this run."}}catch(t){let s=K(t),i=(t instanceof Re?t.code:void 0)??s;return i.includes("transcript_absent")?{status:"absent",message:"No transcript stored for this run."}:i.includes("transcript_expired")?{status:"expired",message:"This run transcript is past its retention window."}:i.includes("run_not_found")?{status:"not-found",message:"Transcript unavailable for this run."}:{status:"error",message:s}}}async loadRun(e,t={}){let s=e.trim();if(!this.transport||!s)return;let i=t.inPlace===!0,a=i?this.loadGeneration:++this.loadGeneration;i||(this.loading=!0,this.error=void 0,this.runIdInput=s,this.cachedTranscript=void 0,this.runView=void 0,this.threadView=void 0,this.threadLayout=void 0,this.threadFocus=void 0,this.transcript=void 0,this.rootEventId=void 0,this.runPageId=void 0,this.lineage=void 0,this.collapsed=new Set,this.steerReplyState=void 0);try{let[l,d]=await Promise.all([this.transport.listEvents?.({run_id:s})??Promise.resolve({events:[],has_more:!1}),this.transport.listRuntimes?this.transport.listRuntimes().catch(()=>({runtimes:this.runtimes})):Promise.resolve({runtimes:this.runtimes})]);if(a!==this.loadGeneration)return;this.runtimes=d.runtimes??this.runtimes;let p=l.events.find(E=>E.root_event_id)?.root_event_id??l.events[0]?.event_id;this.rootEventId=p;let f=l.events.find(E=>E.title==="run-started")??l.events[0];this.runPageId=f?.instance_page_id??l.events.find(E=>E.instance_page_id)?.instance_page_id??void 0;let g=p&&this.transport.listLineage?await this.transport.listLineage({root_event_id:p}).catch(()=>({root_event_id:p,nodes:[]})):{root_event_id:p??s,nodes:[]};if(a!==this.loadGeneration)return;let v=this.transport.getRunToolCalls?await this.transport.getRunToolCalls({run_id:s,limit:100}).catch(()=>({run_id:s,calls:[],next_after:null})):{run_id:s,calls:[],next_after:null};if(a!==this.loadGeneration)return;let m=va(s,l.events,g.nodes??[],this.runtimes),y=i?this.runView:void 0,F=Ir(y?{...m,calls:y.calls,nextAfter:y.nextAfter}:m,v);this.runView=F,this.lineage=p&&g.nodes?.length?{rootEventId:p,nodes:g.nodes}:void 0,this.layoutThread();let T=Fs(l.events,s),L=T!=="Run"?T:F.skill??T,B=se(F.status);if(this.recentRuns=this.recentRuns.map(E=>E.runId===s?{...E,title:L,status:B}:E),i&&this.cachedTranscript?.status==="ready"&&F.status!=="running")return;let N=await this.fetchTranscriptState(s);if(a!==this.loadGeneration)return;this.cachedTranscript=N,this.transcript=N,this.discovered=!0}catch(l){if(a!==this.loadGeneration||i)return;this.error=K(l)}finally{a===this.loadGeneration&&(this.loading=!1)}}layoutThread(){let e=this.lineage?ya(this.lineage.rootEventId,this.lineage.nodes,this.collapsed):void 0;this.threadView=e?.view,this.threadLayout=e?.layout,this.threadFocus=e?.focus}askHost(e,t,s){this.dispatchEvent(new CustomEvent(e,{detail:t,bubbles:!0,composed:!0,cancelable:!0}))&&(this.controlBanner={tone:"warn",text:`This view cannot open it here. ${s}`})}openPage(e){e&&this.askHost("escurel-open-page",{pageId:e},`Page: ${e}`)}openDraft(e){this.askHost("escurel-review-draft",{draftId:e},`Draft: ${e}`)}viewSkill(e){e&&this.askHost("escurel-view-skill",{skill:e},`Skill: ${e}`)}async loadMoreCalls(e){let t=this.runView;if(!t||!this.transport?.getRunToolCalls)return;let s=this.loadGeneration;try{let i=await this.transport.getRunToolCalls({run_id:t.runId,limit:100,after:e});s===this.loadGeneration&&this.runView&&(this.runView=Ir(this.runView,i))}catch(i){if(s!==this.loadGeneration||!this.runView)return;this.controlBanner={tone:"error",text:`Could not load more steps: ${K(i)}`},this.runView={...this.runView}}}async handleThreadMessage(e){let t="nodeId"in e?this.threadView?.nodes.find(s=>s.id===e.nodeId):void 0;switch(e.type){case"toggle-collapse":this.collapsed.delete(e.nodeId)||this.collapsed.add(e.nodeId),this.layoutThread();return;case"expand-all":this.collapsed.clear(),this.layoutThread();return;case"open-node":if(!t)return;t.target.open==="run"?await this.showRun(t.target.runId):t.target.open==="review"&&t.target.draftId?this.openDraft(t.target.draftId):this.openPage(t.pageId);return;case"open-link":e.link==="skill"?this.viewSkill(t?.skill):e.link==="page"?this.openPage(t?.pageId):e.link==="run"&&t?.runId?await this.showRun(t.runId):e.link==="review"&&t?.kind==="draft"&&this.openDraft(t.id);return;case"view-skill":this.viewSkill(e.skill);return;case"open-wikilink":this.askHost("escurel-wikilink",{wikilink:e.wikilink},`Link: ${e.wikilink}`);return;case"start-skill":this.triggerOpen=!0;return;case"promote":case"discard":e.draftId&&this.openDraft(e.draftId);return;case"run-control":e.runId&&await this.handleRunMessage({type:"run-control",action:e.action,runId:e.runId});return;case"refresh":await this.refreshLive();return;case"ready":case"select-node":return;default:}}async showRun(e){this.subTab="detail",this.runView?.runId!==e&&await this.loadRun(e)}async dispatchControl(e){return this.transport?this.transport.sendRunControl?this.transport.sendRunControl(e):ht(this.transport,e):{kind:"refused",message:"No transport connected."}}async runTenantControl(e){if(!this.runnerActionPending){this.runnerActionPending=!0,this.controlBanner=void 0;try{let t=await this.dispatchControl({action:e});t.kind==="refused"?this.controlBanner={tone:"error",text:t.message}:t.kind==="result"?(this.runnerPaused=e==="pause",this.controlBanner={tone:"ok",text:Ye(t.result)}):t.kind==="timeout"&&(this.runnerPaused=e==="pause",this.controlBanner={tone:"warn",text:t.lookupFailed?"Control sent, but the answer could not be read.":"Control sent. Waiting for runner to act."})}finally{this.runnerActionPending=!1}}}async handleRunMessage(e){if(!(!e||typeof e!="object"))switch(e.type){case"load-transcript":{if(this.cachedTranscript&&this.cachedTranscript.status!=="error")this.transcript={...this.cachedTranscript};else if(this.runIdInput.trim()){let t=await this.fetchTranscriptState(this.runIdInput.trim());this.cachedTranscript=t,this.transcript=t}else this.transcript={status:"absent",message:"No run selected."};return}case"open-thread":this.subTab="thread";return;case"open-page":this.openPage(e.pageId);return;case"open-produced":this.openPage(this.runView?.producedPageId);return;case"open-output":{let t=this.runView?.calls.find(s=>s.seq===e.seq)?.output;t?.draftId?this.openDraft(t.draftId):this.openPage(t?.branch?t.basePageId:t?.pageId);return}case"view-skill":this.viewSkill(e.skill);return;case"propose-skill-improvement":{let t=this.runView?.skill;t&&this.askHost("escurel-propose-skill-improvement",{skill:t,runId:this.runView.runId},`Skill: ${t}`);return}case"load-more-calls":await this.loadMoreCalls(e.after);return;case"ready":return;case"refresh":this.runIdInput.trim()?await this.loadRun(this.runIdInput.trim()):await this.discoverRuns();return;case"copy-run-id":this.runIdInput&&await navigator.clipboard?.writeText(this.runIdInput).catch(()=>{});return;case"copy-trace-id":await navigator.clipboard?.writeText(e.traceId).catch(()=>{});return;case"steer":{let t=this.runView?.runId??this.runIdInput.trim();if(!t)return;let s=await this.dispatchControl({action:"inject",runId:t,text:e.text}),i=tn(s);this.steerReplyState=i,this.controlBanner={tone:i.sent?"ok":"error",text:i.message};return}case"run-control":{let t=e.runId||this.runView?.runId||this.runIdInput.trim();if(e.action==="approve"){if(!this.transport?.captureEvent){this.controlBanner={tone:"error",text:"This transport does not support approving plans."};return}let a=this.runView?.skill;if(!a||a.startsWith("escurel:")){this.controlBanner={tone:"error",text:"Cannot approve plan: skill name is unavailable for this run."};return}if(!t){this.controlBanner={tone:"error",text:"Cannot approve plan: run id is unavailable."};return}try{let l=rn({skill:a,...this.runPageId?{pageId:this.runPageId}:{},planRunId:t,...this.runView?.harness?{harness:this.runView.harness}:{}}),d=await this.transport.captureEvent(l);this.controlBanner={tone:"ok",text:`Plan approved; queued event ${d.event_id}.`,...d.run_id?{newRunId:d.run_id}:{}},this.runIdInput.trim()&&await this.loadRun(this.runIdInput.trim())}catch(l){this.controlBanner={tone:"error",text:l instanceof Error?l.message:String(l)}}return}let s;if(e.action==="cancel"&&t)s={action:"cancel",runId:t};else if(e.action==="retry"&&t)s={action:"retry",runId:t};else if(e.action==="requeue"){let a=this.rootEventId;if(!a){this.controlBanner={tone:"error",text:"Cannot requeue: root event ID is unavailable for this run."};return}s={action:"requeue",eventId:a}}if(!s)return;let i=await this.dispatchControl(s);i.kind==="refused"?this.controlBanner={tone:"error",text:i.message}:i.kind==="result"?(this.controlBanner={tone:i.result.outcome==="refused"?"error":"ok",text:Ye(i.result),...i.result.newRunId?{newRunId:i.result.newRunId}:{}},this.runIdInput.trim()&&await this.loadRun(this.runIdInput.trim())):i.kind==="timeout"&&(this.controlBanner={tone:"warn",text:i.lookupFailed?"Request sent, but the answer could not be read.":"Request sent. The runner acts on it as it polls."});return}default:}}render(){let e=!this.loading&&!this.runView&&this.discovered,t=!!(this.threadView&&this.threadLayout&&this.threadFocus),s=pe(this.runtimes),i=s.onlineCount>0,a=this.runFilter.trim().toLowerCase(),l=a?this.recentRuns.filter(p=>p.title.toLowerCase().includes(a)||p.runId.toLowerCase().includes(a)||p.status.toLowerCase().includes(a)):this.recentRuns,d=this.threadView&&this.threadView.nodes.length>0&&this.threadView.nodes.length<=4?this.threadView.nodes:[];return o`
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
          <summary class=${`badge ${i?"ok":"warn"}`}>
            ${i?`${s.onlineCount} runner${s.onlineCount===1?"":"s"} online (${s.liveRuns}/${s.maxConcurrent||"\u221E"}) \u25BE`:"No runner online \u25BE"}
          </summary>
          <div class="runner-popover">
            ${s.onlineRunners.length?s.onlineRunners.map(p=>o`<span class="muted">${p.runner_id}</span>`):o`<span class="muted">No active local or external runner connected.</span>`}
            ${s.harnesses.length?o`<div class="runner-popover-harnesses">
                  ${s.harnesses.map(p=>o`<span class="badge accent">${p.name}</span>`)}
                </div>`:c}
          </div>
        </details>
        ${i?o`<button
              type="button"
              data-action=${this.runnerPaused?"resume-runner":"pause-runner"}
              ?disabled=${this.runnerActionPending}
              @click=${()=>void this.runTenantControl(this.runnerPaused?"resume":"pause")}
            >
              ${this.runnerPaused?"Resume Runner":"Pause Runner"}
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
            ${l.map(p=>o`<button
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
                <span class="run-list-meta">${p.at?J(p.at):p.shortId}</span>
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
                    </div>`:c}
                ${this.error?o`<div class="error-box">${this.error}</div>`:c}
                ${this.loading?o`<div class="muted">Loading run ${this.runIdInput}…</div>`:c}
              </div>`:c}
          ${e?o`<div class="runs-detail-measure">
                <div class="empty-state" role="status">
                  No runs recorded yet. Click + Run Skill or paste a Run ID on the left.
                </div>
              </div>`:this.subTab==="detail"?this.runView?o`<div class="runs-detail-measure">
                    ${d.length?o`<div class="lineage-strip" aria-label="Lineage">
                          <span class="lineage-strip-label">Lineage:</span>
                          ${d.map((p,f)=>o`
                              ${f>0?o`<span class="muted" aria-hidden="true">→</span>`:c}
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
    `}};u([b({attribute:!1})],P.prototype,"transport",2),u([b({type:String})],P.prototype,"initialRunId",2),u([b({type:Boolean})],P.prototype,"hideHeader",2),u([h()],P.prototype,"recentRuns",2),u([h()],P.prototype,"runFilter",2),u([h()],P.prototype,"runnerPaused",2),u([h()],P.prototype,"runView",2),u([h()],P.prototype,"transcript",2),u([h()],P.prototype,"threadView",2),u([h()],P.prototype,"threadLayout",2),u([h()],P.prototype,"threadFocus",2),u([h()],P.prototype,"subTab",2),u([h()],P.prototype,"loading",2),u([h()],P.prototype,"discovered",2),u([h()],P.prototype,"error",2),u([h()],P.prototype,"runIdInput",2),u([h()],P.prototype,"rootEventId",2),u([h()],P.prototype,"runPageId",2),u([h()],P.prototype,"runtimes",2),u([h()],P.prototype,"skills",2),u([h()],P.prototype,"controlBanner",2),u([h()],P.prototype,"steerReplyState",2),u([h()],P.prototype,"triggerOpen",2),u([h()],P.prototype,"runnerActionPending",2);customElements.get("escurel-runs-panel")||customElements.define("escurel-runs-panel",P);function ka(n){return n.map((r,e)=>{let t=r.metadata??{},s=typeof t.run_id=="string"?t.run_id:void 0;return r.role==="assistant"?{kind:"assistant",key:r.msg_id??`row-${e}`,text:r.content,ts:r.ts,status:"ok",...s?{runId:s}:{},drafts:[]}:{kind:"user",key:r.msg_id??`row-${e}`,text:r.content,ts:r.ts}})}var fe=class extends w{constructor(){super(...arguments);this.channel="#supply-chain";this.channels=["#supply-chain","#ops","#general"];this.messages=[];this.sending=!1;this.newChatCounter=1}static{this.styles=[I,$`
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
    `]}updated(e){(e.has("transport")||e.has("channel"))&&this.transport&&queueMicrotask(()=>void this.loadMessages())}async loadMessages(){if(this.transport?.listMessages){this.error=void 0;try{let e=await this.transport.listMessages({chat_group_id:this.channel,limit:100,direction:"asc"});this.messages=e.messages??[]}catch(e){this.error=e instanceof Error?e.message:String(e)}}}async sendMessage(e){let t=e.trim();if(!(!t||!this.transport?.appendMessage||this.sending)){this.sending=!0,this.error=void 0;try{await this.transport.appendMessage({chat_group_id:this.channel,role:"user",content:t}),await this.loadMessages()}catch(s){this.error=s instanceof Error?s.message:String(s)}finally{this.sending=!1}}}async handleChatMessage(e){if(!(!e||typeof e!="object"))switch(e.type){case"send":await this.sendMessage(e.text);return;case"open-conversation":this.channels.includes(e.key)&&(this.channel=e.key);return;case"new-chat":{let t=`#chat-${this.newChatCounter++}`;this.channels=[...this.channels,t],this.messages=[],this.channel=t;return}case"show-run":{let t=this.buildChatState().rows.find(s=>s.key===e.key);t?.kind==="assistant"&&t.runId&&this.dispatchEvent(new CustomEvent("escurel-open-run",{detail:{runId:t.runId},bubbles:!0,composed:!0}));return}case"open-wikilink":this.dispatchEvent(new CustomEvent("escurel-wikilink",{detail:e.wikilink,bubbles:!0,composed:!0}));return;case"review-draft":this.dispatchEvent(new CustomEvent("escurel-review-draft",{detail:{key:e.key,index:e.index},bubbles:!0,composed:!0}));return;default:return}}buildChatState(){return{status:"ready",recent:this.channels.map(e=>({key:e,title:e,when:""})),current:{key:this.channel,title:this.channel},rows:ka(this.messages),focus:[],canSend:!this.sending}}render(){return o`
      ${this.error?o`<div class="error-box">${this.error}</div>`:c}
      <div class="chat-host">
        <escurel-chat
          .state=${this.buildChatState()}
          @escurel-message=${e=>void this.handleChatMessage(e.detail)}
        ></escurel-chat>
      </div>
    `}};u([b({attribute:!1})],fe.prototype,"transport",2),u([b({type:String})],fe.prototype,"channel",2),u([b({type:Array})],fe.prototype,"channels",2),u([h()],fe.prototype,"messages",2),u([h()],fe.prototype,"sending",2),u([h()],fe.prototype,"error",2);customElements.get("escurel-chat-panel")||customElements.define("escurel-chat-panel",fe);var Bs=600;function oe(n){return typeof n=="string"?ce(n,Bs).trim():""}function zs(n){let r=(n.body??"").trim();if(n.label_skill!=="escurel:run")return r==="{}"||r==="[]"||r==="null"?"":ce(r,Bs);let e=Nt(n);switch(n.title){case"run-started":return"Run started.";case"run-attempt":{let t=oe(e.outcome)||"ended",s=At(e.started_at,e.ended_at),i=oe(e.error);return`Attempt ${typeof e.attempt=="number"?e.attempt:"?"} ${t}${s?` after ${s}`:""}${i?`: ${i}`:"."}`}case"run-finished":{let t=oe(e.status),s=oe(e.summary)||oe(e.reason)||oe(e.error);return[`Run ${t?se(t):"finished"}.`,s].filter(Boolean).join(" ")}case"run-progress":{let t=Array.isArray(e.plan)?e.plan:[],s=t.filter(i=>i?.status==="completed").length;return t.length?`Progress: ${s} of ${t.length} steps done.`:"The agent reported progress."}case"run-inject":return oe(e.text)?`Message to the agent: ${oe(e.text)}`:"A message was sent to the agent.";default:return oe(e.summary)||oe(e.reason)}}function Ds(n){let r=(n.body??"").trim();return r.startsWith("{")&&r!=="{}"}var M=class extends w{constructor(){super(...arguments);this.hideHeader=!1;this.tab="inbox";this.inbox={events:[],hasMore:!1};this.log={events:[],hasMore:!1};this.logLabelFilter="escurel:run";this.logLabel="";this.runtimes=[];this.loading=!1;this.errorMessage="";this.statusMessage="";this.assignDrafts={};this.recordSuggestions=[];this.recordSuggestionsLoaded=!1;this.captureOpen=!1;this.captureSkill="";this.capturePageId="";this.captureTitle="";this.captureBody="";this.captureMode="run";this.captureHarness="";this.capturing=!1}static{this.styles=[I,$`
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

      .runner-pill {
        display: inline-flex;
        align-items: center;
        gap: 6px;
        padding: 3px 9px;
        border-radius: 999px;
        font-size: 0.84em;
        border: 1px solid var(--escurel-border);
      }

      .runner-pill.online {
        color: var(--vscode-charts-green);
        background: color-mix(in srgb, currentColor 12%, transparent);
        border-color: color-mix(in srgb, currentColor 35%, transparent);
      }

      .runner-pill.offline {
        color: var(--vscode-charts-orange, var(--vscode-editorWarning-foreground));
        background: color-mix(in srgb, currentColor 12%, transparent);
        border-color: color-mix(in srgb, currentColor 35%, transparent);
      }

      .badge {
        display: inline-flex;
        align-items: center;
        padding: 2px 7px;
        border-radius: 999px;
        font-size: 0.78em;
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
        padding: 5px 8px;
        border-radius: 6px;
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        background: var(--vscode-input-background, #ffffff);
        color: var(--vscode-input-foreground, #0f172a);
        box-sizing: border-box;
      }

      textarea {
        min-height: 54px;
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
        overflow: auto;
        padding: 12px 14px;
        display: flex;
        flex-direction: column;
        gap: 10px;
      }

      .filter-bar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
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
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
      }

      .event-title {
        font-weight: 600;
      }

      .event-meta {
        font-size: 0.84em;
        color: var(--escurel-muted);
        display: flex;
        flex-wrap: wrap;
        gap: 8px;
      }

      .event-body {
        margin: 0;
        font-size: 0.9em;
        white-space: pre-wrap;
        overflow-wrap: anywhere;
      }

      .diag-line {
        font-size: 0.84em;
        color: var(--escurel-muted);
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
      }

      .event-actions {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
        margin-top: 2px;
      }

      .assign-input {
        min-width: 220px;
        flex: 1;
        max-width: 340px;
      }

      .banner {
        width: 100%;
        max-width: 960px;
        margin-inline: auto;
        box-sizing: border-box;
        padding: 8px 10px;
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

      .rows {
        display: flex;
        flex-direction: column;
        gap: 10px;
        width: 100%;
        max-width: 960px;
        margin-inline: auto;
      }

      .event-top {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 10px;
      }

      .event-status-dot {
        display: inline-block;
        width: 7px;
        height: 7px;
        border-radius: 999px;
        background: currentColor;
        margin-right: 5px;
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

      .tabs-spacer {
        margin-right: auto;
      }

      .tabs-actions {
        display: flex;
        align-items: center;
        gap: 8px;
      }

      .event-raw > summary {
        cursor: pointer;
        font-size: 0.85em;
        color: var(--escurel-muted);
      }

      .event-raw > pre {
        margin: 6px 0 0;
        white-space: pre-wrap;
        overflow-wrap: anywhere;
        font-size: 0.85em;
      }

      .empty-state {
        padding: 28px 16px;
        text-align: center;
        color: var(--escurel-muted);
        border: 1px dashed var(--escurel-border);
        border-radius: 8px;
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

      @container (max-width: 720px) {
        header.panel-header,
        .tabs,
        .capture-drawer,
        main.body {
          padding-left: 10px;
          padding-right: 10px;
        }
        .assign-input {
          min-width: 140px;
        }
      }
    `]}updated(e){e.has("transport")&&this.transport&&this.transport!==this.lastTransport&&(this.lastTransport=this.transport,queueMicrotask(()=>void this.refresh()))}async refresh(){if(this.transport){this.loading=!0,this.errorMessage="";try{let[e]=await Promise.all([this.transport.listRuntimes?this.transport.listRuntimes().catch(()=>({runtimes:[]})):Promise.resolve({runtimes:[]}),this.loadInbox(!1),this.tab==="log"?this.loadEventLog(!1):Promise.resolve(),this.loadRecordSuggestions()]);this.runtimes=e.runtimes??[]}catch(e){this.errorMessage=e instanceof Error?e.message:String(e)}finally{this.loading=!1}}}async loadRecordSuggestions(){if(!(!this.transport?.listSkills||!this.transport?.listInstances||this.recordSuggestionsLoaded)){this.recordSuggestionsLoaded=!0;try{let t=(await this.transport.listSkills()).filter(i=>!i.id.startsWith("escurel:")).slice(0,12),s=await Promise.all(t.map(i=>this.transport.listInstances(i.id).then(a=>(a.instances??[]).slice(0,30).map(l=>({pageId:l.page_id,label:typeof l.frontmatter?.title=="string"&&l.frontmatter.title.trim()||typeof l.frontmatter?.name=="string"&&l.frontmatter.name.trim()||l.page_id.replace(/\\/g,"/").split("/").pop()?.replace(/\.md$/i,"")||l.page_id,skill:i.id}))).catch(()=>[])));this.recordSuggestions=s.flat()}catch{this.recordSuggestionsLoaded=!1}}}async loadRows(e,t,s){let i=await s(t?e.cursor:void 0),a=new Map((t?e.events:[]).map(d=>[d.event_id,d])),l=d=>(d.events??[]).forEach(p=>a.set(p.event_id,p));for(l(i);!t&&a.size<e.events.length&&i.has_more&&i.next_cursor;)i=await s(i.next_cursor),l(i);return{events:[...a.values()],...i.next_cursor?{cursor:i.next_cursor}:{},hasMore:!!(i.has_more&&i.next_cursor)}}async loadInbox(e){if(!this.transport?.listInbox)return;let t=e?this.diagnostics:void 0;this.inbox=await this.loadRows(this.inbox,e,async s=>{let i=await this.transport.listInbox({include_diagnostics:!0,limit:50,...s?{cursor:s}:{}});return i.diagnostics&&(t={...i.diagnostics,events:{...t?.events,...i.diagnostics.events}}),i}),this.diagnostics=t}async loadEventLog(e){if(!this.transport?.listEvents)return;let t=this.logLabelFilter.trim()||"escurel:run",s=t===this.logLabel?this.log:{events:[],hasMore:!1},i=await this.loadRows(s,e,a=>this.transport.listEvents({label_skill:t,newest_first:!0,include_system:!0,limit:50,...a?{cursor:a}:{}}));this.logLabel=t,this.log=i}async guard(e){this.errorMessage="";try{await e()}catch(t){this.errorMessage=K(t)}}async switchTab(e){this.tab=e,e==="log"&&await this.guard(()=>this.loadEventLog(!1))}onTabKey(e){let t=this.tab==="inbox"?"log":"inbox",s={ArrowRight:t,ArrowLeft:t,Home:"inbox",End:"log"}[e.key];s&&(e.preventDefault(),this.switchTab(s),this.updateComplete.then(()=>this.renderRoot.querySelector(`#tab-${s}`)?.focus()))}async assign(e){let t=(this.assignDrafts[e]??"").trim();if(!t){this.errorMessage="Choose a record before assigning.";return}if(!this.transport?.assignEvent){this.errorMessage="This transport does not support assign_event.";return}this.assigningId=e,this.errorMessage="";try{await this.transport.assignEvent(e,t),this.lastCaptured=void 0,this.statusMessage=`Assigned ${e} to ${t}.`,this.assignDrafts={...this.assignDrafts,[e]:""},await this.loadInbox(!1)}catch(s){this.errorMessage=s instanceof Error?s.message:String(s)}finally{this.assigningId=void 0}}async submitCapture(){if(!this.transport?.captureEvent){this.errorMessage="This transport does not support capture_event.";return}let e=this.captureSkill.trim();if(!e){this.errorMessage="A label_skill is required to capture an event.";return}this.capturing=!0,this.errorMessage="";try{let t=ut({skill:e,...this.capturePageId.trim()?{pageId:this.capturePageId.trim()}:{},mode:this.captureMode,...this.captureHarness.trim()?{harness:this.captureHarness.trim()}:{},...this.captureTitle.trim()?{title:this.captureTitle.trim()}:{},...this.captureBody.trim()?{body:this.captureBody.trim()}:{}}),s=await this.transport.captureEvent(t);this.lastCaptured={eventId:s.event_id,...s.run_id?{runId:s.run_id}:{}},this.statusMessage=`Captured event ${s.event_id}.`,this.captureTitle="",this.captureBody="",await this.loadInbox(!1)}catch(t){this.errorMessage=t instanceof Error?t.message:String(t)}finally{this.capturing=!1}}emitOpenPage(e){this.dispatchEvent(new CustomEvent("escurel-open-page",{detail:{pageId:e},bubbles:!0,composed:!0}))}emitOpenRun(e){this.dispatchEvent(new CustomEvent("escurel-open-run",{detail:e,bubbles:!0,composed:!0}))}emitStartRunner(){this.dispatchEvent(new CustomEvent("escurel-start-runner",{bubbles:!0,composed:!0}))}diagTone(e){return e==="eligible"||e==="ready"||e==="processed"?"ok":e==="claimed"?"accent":e==="incomplete"||e==="unavailable"||e==="awaiting_assignment"||e==="queued"?"warn":e==="requirements_unmet"||e==="rejected"||e==="error"||e==="dead_letter"?"bad":"accent"}renderCaptureDrawer(){if(!this.captureOpen)return c;let e=pe(this.runtimes);return o`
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
            ${this.capturing?"Capturing\u2026":"Capture & Trigger"}
          </button>
          <button
            type="button"
            @click=${()=>{this.captureOpen=!1}}
          >
            Cancel
          </button>
        </div>
      </section>
    `}humanizeSkillLabel(e){return e.replace(/[_-]+/g," ").replace(/\b\w/g,t=>t.toUpperCase())}humanizeStatus(e,t){let s=t?.state??"";return e.status==="processed"||s==="processed"?{label:"Processed",tone:"ok"}:s==="eligible"||s==="ready"?{label:"Ready",tone:"ok",...t?.reason?{hint:t.reason}:{}}:s==="claimed"?{label:"Agent working",tone:"accent",hint:"Agent working on this now\u2026"}:s==="incomplete"?{label:"Incomplete",tone:"warn",...t?.reason?{hint:t.reason}:{}}:s==="requirements_unmet"||s==="unavailable"?{label:"Paused",tone:"warn",hint:"Paused \u2014 start the local runner to process this item."}:s==="awaiting_assignment"||!e.instance_page_id&&!e.run_id?{label:"Needs assignment",tone:"warn",hint:"Assign to a record so an agent can work on it."}:s==="dead_letter"||s==="error"||s==="rejected"?{label:"Failed",tone:"bad",...t?.reason?{hint:t.reason}:{}}:{label:e.status==="inbox"?"Waiting":e.status,tone:this.diagTone(s||e.status),...t?.reason?{hint:t.reason}:{}}}resolveTargetLabel(e){let t=this.recordSuggestions.find(i=>i.pageId===e);return t?`${t.label} (${this.humanizeSkillLabel(t.skill)})`:(e.replace(/\\/g,"/").split("/").pop()??e).replace(/\.md$/i,"")}renderEventCard(e,t){let s=t?this.diagnostics?.events?.[e.event_id]:void 0,i=zs(e),a=this.assignDrafts[e.event_id]??"",l=this.humanizeStatus(e,s),d=`inbox-records-${e.event_id.replace(/[^a-zA-Z0-9_-]/g,"")}`;return o`
      <article class="event-card" data-event-id=${e.event_id}>
        <div class="event-top">
          <span class="event-title">${e.title||e.event_id}</span>
          <span class=${`badge ${l.tone}`} data-diag-state=${s?.state??""}>
            <span class="event-status-dot" aria-hidden="true"></span>${l.label}
          </span>
        </div>
        <div class="event-meta">
          <span>${this.humanizeSkillLabel(e.label_skill)}</span>
          ${e.source?o`<span>· ${this.humanizeSkillLabel(e.source)}</span>`:c}
          ${e.at?o`<span>· ${J(e.at)}</span>`:c}
          ${e.instance_page_id?o`<span>· ${this.resolveTargetLabel(e.instance_page_id)}</span>`:o`<span>· Unassigned</span>`}
        </div>
        ${i?o`<p class="event-body">${i}</p>`:c}
        ${l.hint?o`<div class="diag-line">${l.hint}</div>`:c}
        <div class="event-actions">
          ${e.instance_page_id?o`<button
                type="button"
                data-open-page=${e.instance_page_id}
                @click=${()=>this.emitOpenPage(e.instance_page_id)}
              >
                Open record
              </button>`:t?o`
                  <input
                    type="text"
                    class="assign-input"
                    list=${d}
                    placeholder="Search or pick a record…"
                    data-assign-input=${e.event_id}
                    .value=${a}
                    @input=${p=>{this.assignDrafts={...this.assignDrafts,[e.event_id]:p.target.value}}}
                  />
                  ${this.recordSuggestions.length?o`<datalist id=${d}>
                        ${this.recordSuggestions.map(p=>o`<option value=${p.pageId}>${p.label} (${p.skill})</option>`)}
                      </datalist>`:c}
                  <button
                    type="button"
                    class="primary"
                    data-assign-btn=${e.event_id}
                    ?disabled=${this.assigningId===e.event_id}
                    @click=${()=>void this.assign(e.event_id)}
                  >
                    ${this.assigningId===e.event_id?"Assigning\u2026":"Assign"}
                  </button>
                `:c}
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
            ${s?.reason?o`<span>Diagnostic: ${s.reason}</span>`:c}
            ${Ds(e)?o`<details class="event-raw">
                  <summary>Raw event data</summary>
                  <pre>${zt(e.body??void 0)}</pre>
                </details>`:c}
          </div>
        </details>
      </article>
    `}render(){let e=pe(this.runtimes),t=e.onlineCount>0,s=o`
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
    `;return o`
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
          Inbox (${this.inbox.events.length})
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

      <main class="body">
        ${this.errorMessage?o`<div class="banner error" role="alert">${this.errorMessage}</div>`:c}
        ${this.statusMessage?o`<div class="banner ok" role="status">
              <span>${this.statusMessage}</span>
              ${this.lastCaptured?o`<button
                    type="button"
                    class="link"
                    @click=${()=>this.emitOpenRun({eventId:this.lastCaptured.eventId,...this.lastCaptured.runId?{runId:this.lastCaptured.runId}:{}})}
                  >
                    Open run →
                  </button>`:c}
            </div>`:c}

        <div id="events-panel" class="rows" role="tabpanel" aria-labelledby=${`tab-${this.tab}`}>
        ${this.tab==="inbox"?this.inbox.events.length?o`
                ${this.inbox.events.map(i=>this.renderEventCard(i,!0))}
                ${this.inbox.hasMore?o`<button type="button" @click=${()=>void this.guard(()=>this.loadInbox(!0))}>
                      Load more
                    </button>`:c}
              `:o`<div class="empty-state" role="status">
                ${this.loading?"Loading inbox\u2026":"Inbox is clear. Capture an event to trigger a run."}
              </div>`:o`
              <div class="filter-bar">
                <label for="log-label-filter">Filter by skill</label>
                <input
                  id="log-label-filter"
                  type="text"
                  name="log-label-filter"
                  placeholder="escurel:run"
                  .value=${this.logLabelFilter}
                  @input=${i=>{this.logLabelFilter=i.target.value}}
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
                    ${this.log.events.map(i=>this.renderEventCard(i,!1))}
                    ${this.log.hasMore?o`<button type="button" @click=${()=>void this.guard(()=>this.loadEventLog(!0))}>
                          Load more
                        </button>`:c}
                  `:o`<div class="empty-state" role="status">
                    No events found for <code>${this.logLabelFilter||"escurel:run"}</code>.
                  </div>`}
            `}
        </div>
      </main>
    `}};u([b({attribute:!1})],M.prototype,"transport",2),u([b({type:Boolean})],M.prototype,"hideHeader",2),u([h()],M.prototype,"tab",2),u([h()],M.prototype,"inbox",2),u([h()],M.prototype,"diagnostics",2),u([h()],M.prototype,"log",2),u([h()],M.prototype,"logLabelFilter",2),u([h()],M.prototype,"runtimes",2),u([h()],M.prototype,"loading",2),u([h()],M.prototype,"errorMessage",2),u([h()],M.prototype,"statusMessage",2),u([h()],M.prototype,"assignDrafts",2),u([h()],M.prototype,"assigningId",2),u([h()],M.prototype,"recordSuggestions",2),u([h()],M.prototype,"captureOpen",2),u([h()],M.prototype,"captureSkill",2),u([h()],M.prototype,"capturePageId",2),u([h()],M.prototype,"captureTitle",2),u([h()],M.prototype,"captureBody",2),u([h()],M.prototype,"captureMode",2),u([h()],M.prototype,"captureHarness",2),u([h()],M.prototype,"capturing",2),u([h()],M.prototype,"lastCaptured",2);customElements.get("escurel-inbox-panel")||customElements.define("escurel-inbox-panel",M);function Eh(n){return new ue({workspace:n})}function Ah(n,r){let e=document.createElement("escurel-knowledge-explorer");return r.initialPageId&&(e.initialPageId=r.initialPageId),e.hostCapabilities=["show-runs","open-run","open-thread"],e.transport=new ue({workspace:r.workspace}),n.replaceChildren(e),e}function Ph(n,r){let e=document.createElement("escurel-inspector-shell");return r.activeTab&&(e.activeTab=r.activeTab),r.initialQueryRef&&(e.initialQueryRef=r.initialQueryRef),r.defaultToolProfile&&(e.defaultToolProfile=r.defaultToolProfile),e.transport=new ue({workspace:r.workspace}),n.replaceChildren(e),e}function Mh(n,r){let e=document.createElement("escurel-runs-panel");return r.initialRunId&&(e.initialRunId=r.initialRunId),e.transport=new ue({workspace:r.workspace}),n.replaceChildren(e),e}function Fh(n,r){let e=document.createElement("escurel-chat-panel");return r.channel&&(e.channel=r.channel),r.channels&&(e.channels=r.channels),e.transport=new ue({workspace:r.workspace}),n.replaceChildren(e),e}function Lh(n,r){let e=document.createElement("escurel-inbox-panel");return e.transport=new ue({workspace:r.workspace}),n.replaceChildren(e),e}export{nn as AGENT_SKILL_ID,_r as EscurelChat,fe as EscurelChatPanel,mr as EscurelDetails,M as EscurelInboxPanel,A as EscurelInspectorShell,_ as EscurelKnowledgeExplorer,Be as EscurelOverview,ie as EscurelPageAsUi,Bt as EscurelReviewPreview,X as EscurelRunDetail,Oe as EscurelRunTranscript,P as EscurelRunsPanel,De as EscurelSkillPage,G as EscurelThreadCanvas,D as EscurelTriggerDialog,Ws as KNOWLEDGE_EXTRA_TOOL_NAMES,qs as KNOWLEDGE_PROFILE_TOOL_NAMES,js as KNOWLEDGE_PROFILE_TOOL_SET,du as MAX_ZOOM,au as MIN_ZOOM,Wa as NIDOREL_LIGHT_CSS,oi as NIDOREL_LIGHT_TOKENS,Ar as PERSONAL_PROFILE_TOOL_NAMES,Us as PERSONAL_PROFILE_TOOL_SET,pi as RUN_CONTROL_LABEL,ui as RUN_CONTROL_RESULT_LABEL,ue as TauriTransport,rn as buildApprovalEvent,on as buildListInstancesArgs,ut as buildManualTriggerEvent,hi as buildRunControlEvent,ya as buildThreadGraph,xs as clampZoom,As as collectRecentRuns,Eh as createTauriTransport,nr as deriveCapabilities,Qr as fieldRows,st as filterToolsByProfile,ys as fitToBounds,Ro as isDuplicateDocumentBody,Fh as mountEscurelChat,Ah as mountEscurelExplorer,Lh as mountEscurelInbox,Ph as mountEscurelInspector,Mh as mountEscurelRuns,dn as normalizeNeighbours,sr as normalizeToolDescriptors,ks as panToReveal,bs as personIcon,ln as resolveCapabilities,ht as sendRunControlViaTransport,ct as splitButton,pe as summarizeOnlineRuntimes,I as theme,an as toServerNeighbourDirection,vs as typeIcon,sn as unwrapMcpToolResult,kr as zoomAboutPoint};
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
