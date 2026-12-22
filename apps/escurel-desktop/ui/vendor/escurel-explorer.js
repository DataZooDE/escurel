var es=Object.defineProperty;var ts=Object.getOwnPropertyDescriptor;var u=(n,r,e,t)=>{for(var s=t>1?void 0:t?ts(r,e):r,i=n.length-1,a;i>=0;i--)(a=n[i])&&(s=(t?a(r,e,s):a(s))||s);return t&&s&&es(r,e,s),s};var Xt=["list_skills","list_instances","search","resolve","expand","neighbours","update_page","delete_page","ingest_upload","provenance_ancestry"],rs=["fetch_blob","validate","capture_event","list_events","list_inbox","assign_event","query_instance","list_drafts","diff_draft","promote_draft","discard_draft"],ns=[...Xt,...rs],ss=new Set(Xt),is=new Set(ns);function Oe(n,r){return r==="personal"?n.filter(e=>ss.has(e.name)):r==="knowledge"?n.filter(e=>is.has(e.name)):[...n]}var Be=globalThis,De=Be.ShadowRoot&&(Be.ShadyCSS===void 0||Be.ShadyCSS.nativeShadow)&&"adoptedStyleSheets"in Document.prototype&&"replace"in CSSStyleSheet.prototype,gt=Symbol(),Zt=new WeakMap,ye=class{constructor(r,e,t){if(this._$cssResult$=!0,t!==gt)throw Error("CSSResult is not constructable. Use `unsafeCSS` or `css` instead.");this.cssText=r,this.t=e}get styleSheet(){let r=this.o,e=this.t;if(De&&r===void 0){let t=e!==void 0&&e.length===1;t&&(r=Zt.get(e)),r===void 0&&((this.o=r=new CSSStyleSheet).replaceSync(this.cssText),t&&Zt.set(e,r))}return r}toString(){return this.cssText}},Jt=n=>new ye(typeof n=="string"?n:n+"",void 0,gt),k=(n,...r)=>{let e=n.length===1?n[0]:r.reduce((t,s,i)=>t+(a=>{if(a._$cssResult$===!0)return a.cssText;if(typeof a=="number")return a;throw Error("Value passed to 'css' function must be a 'css' function result: "+a+". Use 'unsafeCSS' to pass non-literal values, but take care to ensure page security.")})(s)+n[i+1],n[0]);return new ye(e,n,gt)},er=(n,r)=>{if(De)n.adoptedStyleSheets=r.map(e=>e instanceof CSSStyleSheet?e:e.styleSheet);else for(let e of r){let t=document.createElement("style"),s=Be.litNonce;s!==void 0&&t.setAttribute("nonce",s),t.textContent=e.cssText,n.appendChild(t)}},mt=De?n=>n:n=>n instanceof CSSStyleSheet?(r=>{let e="";for(let t of r.cssRules)e+=t.cssText;return Jt(e)})(n):n;var{is:os,defineProperty:as,getOwnPropertyDescriptor:ds,getOwnPropertyNames:ls,getOwnPropertySymbols:cs,getPrototypeOf:us}=Object,ze=globalThis,tr=ze.trustedTypes,ps=tr?tr.emptyScript:"",hs=ze.reactiveElementPolyfillSupport,ke=(n,r)=>n,we={toAttribute(n,r){switch(r){case Boolean:n=n?ps:null;break;case Object:case Array:n=n==null?n:JSON.stringify(n)}return n},fromAttribute(n,r){let e=n;switch(r){case Boolean:e=n!==null;break;case Number:e=n===null?null:Number(n);break;case Object:case Array:try{e=JSON.parse(n)}catch{e=null}}return e}},Ne=(n,r)=>!os(n,r),rr={attribute:!0,type:String,converter:we,reflect:!1,useDefault:!1,hasChanged:Ne};Symbol.metadata??=Symbol("metadata"),ze.litPropertyMetadata??=new WeakMap;var K=class extends HTMLElement{static addInitializer(r){this._$Ei(),(this.l??=[]).push(r)}static get observedAttributes(){return this.finalize(),this._$Eh&&[...this._$Eh.keys()]}static createProperty(r,e=rr){if(e.state&&(e.attribute=!1),this._$Ei(),this.prototype.hasOwnProperty(r)&&((e=Object.create(e)).wrapped=!0),this.elementProperties.set(r,e),!e.noAccessor){let t=Symbol(),s=this.getPropertyDescriptor(r,t,e);s!==void 0&&as(this.prototype,r,s)}}static getPropertyDescriptor(r,e,t){let{get:s,set:i}=ds(this.prototype,r)??{get(){return this[e]},set(a){this[e]=a}};return{get:s,set(a){let d=s?.call(this);i?.call(this,a),this.requestUpdate(r,d,t)},configurable:!0,enumerable:!0}}static getPropertyOptions(r){return this.elementProperties.get(r)??rr}static _$Ei(){if(this.hasOwnProperty(ke("elementProperties")))return;let r=us(this);r.finalize(),r.l!==void 0&&(this.l=[...r.l]),this.elementProperties=new Map(r.elementProperties)}static finalize(){if(this.hasOwnProperty(ke("finalized")))return;if(this.finalized=!0,this._$Ei(),this.hasOwnProperty(ke("properties"))){let e=this.properties,t=[...ls(e),...cs(e)];for(let s of t)this.createProperty(s,e[s])}let r=this[Symbol.metadata];if(r!==null){let e=litPropertyMetadata.get(r);if(e!==void 0)for(let[t,s]of e)this.elementProperties.set(t,s)}this._$Eh=new Map;for(let[e,t]of this.elementProperties){let s=this._$Eu(e,t);s!==void 0&&this._$Eh.set(s,e)}this.elementStyles=this.finalizeStyles(this.styles)}static finalizeStyles(r){let e=[];if(Array.isArray(r)){let t=new Set(r.flat(1/0).reverse());for(let s of t)e.unshift(mt(s))}else r!==void 0&&e.push(mt(r));return e}static _$Eu(r,e){let t=e.attribute;return t===!1?void 0:typeof t=="string"?t:typeof r=="string"?r.toLowerCase():void 0}constructor(){super(),this._$Ep=void 0,this.isUpdatePending=!1,this.hasUpdated=!1,this._$Em=null,this._$Ev()}_$Ev(){this._$ES=new Promise(r=>this.enableUpdating=r),this._$AL=new Map,this._$E_(),this.requestUpdate(),this.constructor.l?.forEach(r=>r(this))}addController(r){(this._$EO??=new Set).add(r),this.renderRoot!==void 0&&this.isConnected&&r.hostConnected?.()}removeController(r){this._$EO?.delete(r)}_$E_(){let r=new Map,e=this.constructor.elementProperties;for(let t of e.keys())this.hasOwnProperty(t)&&(r.set(t,this[t]),delete this[t]);r.size>0&&(this._$Ep=r)}createRenderRoot(){let r=this.shadowRoot??this.attachShadow(this.constructor.shadowRootOptions);return er(r,this.constructor.elementStyles),r}connectedCallback(){this.renderRoot??=this.createRenderRoot(),this.enableUpdating(!0),this._$EO?.forEach(r=>r.hostConnected?.())}enableUpdating(r){}disconnectedCallback(){this._$EO?.forEach(r=>r.hostDisconnected?.())}attributeChangedCallback(r,e,t){this._$AK(r,t)}_$ET(r,e){let t=this.constructor.elementProperties.get(r),s=this.constructor._$Eu(r,t);if(s!==void 0&&t.reflect===!0){let i=(t.converter?.toAttribute!==void 0?t.converter:we).toAttribute(e,t.type);this._$Em=r,i==null?this.removeAttribute(s):this.setAttribute(s,i),this._$Em=null}}_$AK(r,e){let t=this.constructor,s=t._$Eh.get(r);if(s!==void 0&&this._$Em!==s){let i=t.getPropertyOptions(s),a=typeof i.converter=="function"?{fromAttribute:i.converter}:i.converter?.fromAttribute!==void 0?i.converter:we;this._$Em=s;let d=a.fromAttribute(e,i.type);this[s]=d??this._$Ej?.get(s)??d,this._$Em=null}}requestUpdate(r,e,t,s=!1,i){if(r!==void 0){let a=this.constructor;if(s===!1&&(i=this[r]),t??=a.getPropertyOptions(r),!((t.hasChanged??Ne)(i,e)||t.useDefault&&t.reflect&&i===this._$Ej?.get(r)&&!this.hasAttribute(a._$Eu(r,t))))return;this.C(r,e,t)}this.isUpdatePending===!1&&(this._$ES=this._$EP())}C(r,e,{useDefault:t,reflect:s,wrapped:i},a){t&&!(this._$Ej??=new Map).has(r)&&(this._$Ej.set(r,a??e??this[r]),i!==!0||a!==void 0)||(this._$AL.has(r)||(this.hasUpdated||t||(e=void 0),this._$AL.set(r,e)),s===!0&&this._$Em!==r&&(this._$Eq??=new Set).add(r))}async _$EP(){this.isUpdatePending=!0;try{await this._$ES}catch(e){Promise.reject(e)}let r=this.scheduleUpdate();return r!=null&&await r,!this.isUpdatePending}scheduleUpdate(){return this.performUpdate()}performUpdate(){if(!this.isUpdatePending)return;if(!this.hasUpdated){if(this.renderRoot??=this.createRenderRoot(),this._$Ep){for(let[s,i]of this._$Ep)this[s]=i;this._$Ep=void 0}let t=this.constructor.elementProperties;if(t.size>0)for(let[s,i]of t){let{wrapped:a}=i,d=this[s];a!==!0||this._$AL.has(s)||d===void 0||this.C(s,void 0,i,d)}}let r=!1,e=this._$AL;try{r=this.shouldUpdate(e),r?(this.willUpdate(e),this._$EO?.forEach(t=>t.hostUpdate?.()),this.update(e)):this._$EM()}catch(t){throw r=!1,this._$EM(),t}r&&this._$AE(e)}willUpdate(r){}_$AE(r){this._$EO?.forEach(e=>e.hostUpdated?.()),this.hasUpdated||(this.hasUpdated=!0,this.firstUpdated(r)),this.updated(r)}_$EM(){this._$AL=new Map,this.isUpdatePending=!1}get updateComplete(){return this.getUpdateComplete()}getUpdateComplete(){return this._$ES}shouldUpdate(r){return!0}update(r){this._$Eq&&=this._$Eq.forEach(e=>this._$ET(e,this[e])),this._$EM()}updated(r){}firstUpdated(r){}};K.elementStyles=[],K.shadowRootOptions={mode:"open"},K[ke("elementProperties")]=new Map,K[ke("finalized")]=new Map,hs?.({ReactiveElement:K}),(ze.reactiveElementVersions??=[]).push("2.1.2");var wt=globalThis,nr=n=>n,He=wt.trustedTypes,sr=He?He.createPolicy("lit-html",{createHTML:n=>n}):void 0,cr="$lit$",ee=`lit$${Math.random().toFixed(9).slice(2)}$`,ur="?"+ee,gs=`<${ur}>`,de=document,_e=()=>de.createComment(""),Re=n=>n===null||typeof n!="object"&&typeof n!="function",$t=Array.isArray,ms=n=>$t(n)||typeof n?.[Symbol.iterator]=="function",ft=`[ 	
\f\r]`,$e=/<(?:(!--|\/[^a-zA-Z])|(\/?[a-zA-Z][^>\s]*)|(\/?$))/g,ir=/-->/g,or=/>/g,oe=RegExp(`>|${ft}(?:([^\\s"'>=/]+)(${ft}*=${ft}*(?:[^ 	
\f\r"'\`<>=]|("|')|))|$)`,"g"),ar=/'/g,dr=/"/g,pr=/^(?:script|style|textarea|title)$/i,_t=n=>(r,...e)=>({_$litType$:n,strings:r,values:e}),o=_t(1),L=_t(2),ko=_t(3),W=Symbol.for("lit-noChange"),c=Symbol.for("lit-nothing"),lr=new WeakMap,ae=de.createTreeWalker(de,129);function hr(n,r){if(!$t(n)||!n.hasOwnProperty("raw"))throw Error("invalid template strings array");return sr!==void 0?sr.createHTML(r):r}var fs=(n,r)=>{let e=n.length-1,t=[],s,i=r===2?"<svg>":r===3?"<math>":"",a=$e;for(let d=0;d<e;d++){let l=n[d],p,g,m=-1,x=0;for(;x<l.length&&(a.lastIndex=x,g=a.exec(l),g!==null);)x=a.lastIndex,a===$e?g[1]==="!--"?a=ir:g[1]!==void 0?a=or:g[2]!==void 0?(pr.test(g[2])&&(s=RegExp("</"+g[2],"g")),a=oe):g[3]!==void 0&&(a=oe):a===oe?g[0]===">"?(a=s??$e,m=-1):g[1]===void 0?m=-2:(m=a.lastIndex-g[2].length,p=g[1],a=g[3]===void 0?oe:g[3]==='"'?dr:ar):a===dr||a===ar?a=oe:a===ir||a===or?a=$e:(a=oe,s=void 0);let b=a===oe&&n[d+1].startsWith("/>")?" ":"";i+=a===$e?l+gs:m>=0?(t.push(p),l.slice(0,m)+cr+l.slice(m)+ee+b):l+ee+(m===-2?d:b)}return[hr(n,i+(n[e]||"<?>")+(r===2?"</svg>":r===3?"</math>":"")),t]},Te=class n{constructor({strings:r,_$litType$:e},t){let s;this.parts=[];let i=0,a=0,d=r.length-1,l=this.parts,[p,g]=fs(r,e);if(this.el=n.createElement(p,t),ae.currentNode=this.el.content,e===2||e===3){let m=this.el.content.firstChild;m.replaceWith(...m.childNodes)}for(;(s=ae.nextNode())!==null&&l.length<d;){if(s.nodeType===1){if(s.hasAttributes())for(let m of s.getAttributeNames())if(m.endsWith(cr)){let x=g[a++],b=s.getAttribute(m).split(ee),$=/([.?@])?(.*)/.exec(x);l.push({type:1,index:i,name:$[2],strings:b,ctor:$[1]==="."?bt:$[1]==="?"?xt:$[1]==="@"?yt:pe}),s.removeAttribute(m)}else m.startsWith(ee)&&(l.push({type:6,index:i}),s.removeAttribute(m));if(pr.test(s.tagName)){let m=s.textContent.split(ee),x=m.length-1;if(x>0){s.textContent=He?He.emptyScript:"";for(let b=0;b<x;b++)s.append(m[b],_e()),ae.nextNode(),l.push({type:2,index:++i});s.append(m[x],_e())}}}else if(s.nodeType===8)if(s.data===ur)l.push({type:2,index:i});else{let m=-1;for(;(m=s.data.indexOf(ee,m+1))!==-1;)l.push({type:7,index:i}),m+=ee.length-1}i++}}static createElement(r,e){let t=de.createElement("template");return t.innerHTML=r,t}};function ue(n,r,e=n,t){if(r===W)return r;let s=t!==void 0?e._$Co?.[t]:e._$Cl,i=Re(r)?void 0:r._$litDirective$;return s?.constructor!==i&&(s?._$AO?.(!1),i===void 0?s=void 0:(s=new i(n),s._$AT(n,e,t)),t!==void 0?(e._$Co??=[])[t]=s:e._$Cl=s),s!==void 0&&(r=ue(n,s._$AS(n,r.values),s,t)),r}var vt=class{constructor(r,e){this._$AV=[],this._$AN=void 0,this._$AD=r,this._$AM=e}get parentNode(){return this._$AM.parentNode}get _$AU(){return this._$AM._$AU}u(r){let{el:{content:e},parts:t}=this._$AD,s=(r?.creationScope??de).importNode(e,!0);ae.currentNode=s;let i=ae.nextNode(),a=0,d=0,l=t[0];for(;l!==void 0;){if(a===l.index){let p;l.type===2?p=new Se(i,i.nextSibling,this,r):l.type===1?p=new l.ctor(i,l.name,l.strings,this,r):l.type===6&&(p=new kt(i,this,r)),this._$AV.push(p),l=t[++d]}a!==l?.index&&(i=ae.nextNode(),a++)}return ae.currentNode=de,s}p(r){let e=0;for(let t of this._$AV)t!==void 0&&(t.strings!==void 0?(t._$AI(r,t,e),e+=t.strings.length-2):t._$AI(r[e])),e++}},Se=class n{get _$AU(){return this._$AM?._$AU??this._$Cv}constructor(r,e,t,s){this.type=2,this._$AH=c,this._$AN=void 0,this._$AA=r,this._$AB=e,this._$AM=t,this.options=s,this._$Cv=s?.isConnected??!0}get parentNode(){let r=this._$AA.parentNode,e=this._$AM;return e!==void 0&&r?.nodeType===11&&(r=e.parentNode),r}get startNode(){return this._$AA}get endNode(){return this._$AB}_$AI(r,e=this){r=ue(this,r,e),Re(r)?r===c||r==null||r===""?(this._$AH!==c&&this._$AR(),this._$AH=c):r!==this._$AH&&r!==W&&this._(r):r._$litType$!==void 0?this.$(r):r.nodeType!==void 0?this.T(r):ms(r)?this.k(r):this._(r)}O(r){return this._$AA.parentNode.insertBefore(r,this._$AB)}T(r){this._$AH!==r&&(this._$AR(),this._$AH=this.O(r))}_(r){this._$AH!==c&&Re(this._$AH)?this._$AA.nextSibling.data=r:this.T(de.createTextNode(r)),this._$AH=r}$(r){let{values:e,_$litType$:t}=r,s=typeof t=="number"?this._$AC(r):(t.el===void 0&&(t.el=Te.createElement(hr(t.h,t.h[0]),this.options)),t);if(this._$AH?._$AD===s)this._$AH.p(e);else{let i=new vt(s,this),a=i.u(this.options);i.p(e),this.T(a),this._$AH=i}}_$AC(r){let e=lr.get(r.strings);return e===void 0&&lr.set(r.strings,e=new Te(r)),e}k(r){$t(this._$AH)||(this._$AH=[],this._$AR());let e=this._$AH,t,s=0;for(let i of r)s===e.length?e.push(t=new n(this.O(_e()),this.O(_e()),this,this.options)):t=e[s],t._$AI(i),s++;s<e.length&&(this._$AR(t&&t._$AB.nextSibling,s),e.length=s)}_$AR(r=this._$AA.nextSibling,e){for(this._$AP?.(!1,!0,e);r!==this._$AB;){let t=nr(r).nextSibling;nr(r).remove(),r=t}}setConnected(r){this._$AM===void 0&&(this._$Cv=r,this._$AP?.(r))}},pe=class{get tagName(){return this.element.tagName}get _$AU(){return this._$AM._$AU}constructor(r,e,t,s,i){this.type=1,this._$AH=c,this._$AN=void 0,this.element=r,this.name=e,this._$AM=s,this.options=i,t.length>2||t[0]!==""||t[1]!==""?(this._$AH=Array(t.length-1).fill(new String),this.strings=t):this._$AH=c}_$AI(r,e=this,t,s){let i=this.strings,a=!1;if(i===void 0)r=ue(this,r,e,0),a=!Re(r)||r!==this._$AH&&r!==W,a&&(this._$AH=r);else{let d=r,l,p;for(r=i[0],l=0;l<i.length-1;l++)p=ue(this,d[t+l],e,l),p===W&&(p=this._$AH[l]),a||=!Re(p)||p!==this._$AH[l],p===c?r=c:r!==c&&(r+=(p??"")+i[l+1]),this._$AH[l]=p}a&&!s&&this.j(r)}j(r){r===c?this.element.removeAttribute(this.name):this.element.setAttribute(this.name,r??"")}},bt=class extends pe{constructor(){super(...arguments),this.type=3}j(r){this.element[this.name]=r===c?void 0:r}},xt=class extends pe{constructor(){super(...arguments),this.type=4}j(r){this.element.toggleAttribute(this.name,!!r&&r!==c)}},yt=class extends pe{constructor(r,e,t,s,i){super(r,e,t,s,i),this.type=5}_$AI(r,e=this){if((r=ue(this,r,e,0)??c)===W)return;let t=this._$AH,s=r===c&&t!==c||r.capture!==t.capture||r.once!==t.once||r.passive!==t.passive,i=r!==c&&(t===c||s);s&&this.element.removeEventListener(this.name,this,t),i&&this.element.addEventListener(this.name,this,r),this._$AH=r}handleEvent(r){typeof this._$AH=="function"?this._$AH.call(this.options?.host??this.element,r):this._$AH.handleEvent(r)}},kt=class{constructor(r,e,t){this.element=r,this.type=6,this._$AN=void 0,this._$AM=e,this.options=t}get _$AU(){return this._$AM._$AU}_$AI(r){ue(this,r)}};var vs=wt.litHtmlPolyfillSupport;vs?.(Te,Se),(wt.litHtmlVersions??=[]).push("3.3.3");var gr=(n,r,e)=>{let t=e?.renderBefore??r,s=t._$litPart$;if(s===void 0){let i=e?.renderBefore??null;t._$litPart$=s=new Se(r.insertBefore(_e(),i),i,void 0,e??{})}return s._$AI(n),s};var Rt=globalThis,y=class extends K{constructor(){super(...arguments),this.renderOptions={host:this},this._$Do=void 0}createRenderRoot(){let r=super.createRenderRoot();return this.renderOptions.renderBefore??=r.firstChild,r}update(r){let e=this.render();this.hasUpdated||(this.renderOptions.isConnected=this.isConnected),super.update(r),this._$Do=gr(e,this.renderRoot,this.renderOptions)}connectedCallback(){super.connectedCallback(),this._$Do?.setConnected(!0)}disconnectedCallback(){super.disconnectedCallback(),this._$Do?.setConnected(!1)}render(){return W}};y._$litElement$=!0,y.finalized=!0,Rt.litElementHydrateSupport?.({LitElement:y});var bs=Rt.litElementPolyfillSupport;bs?.({LitElement:y});(Rt.litElementVersions??=[]).push("4.2.2");var _=k`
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
`,We=k`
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
`,mr=k`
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
`;var xs=Object.freeze({"--vscode-font-family":'system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif',"--vscode-font-size":"13px","--vscode-editor-font-family":"ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace","--vscode-editor-background":"#FFFFFF","--vscode-sideBar-background":"#F8FAFC","--vscode-editorWidget-background":"#F8FAFC","--vscode-menu-background":"#FFFFFF","--vscode-menu-foreground":"#0F172A","--vscode-menu-border":"#E2E8F0","--vscode-menu-selectionBackground":"#F1F5F9","--vscode-menu-selectionForeground":"#0F172A","--vscode-foreground":"#0F172A","--vscode-descriptionForeground":"#475569","--vscode-widget-border":"#E2E8F0","--vscode-panel-border":"#E2E8F0","--vscode-focusBorder":"#0B4F4A","--vscode-button-background":"#0B4F4A","--vscode-button-foreground":"#FFFFFF","--vscode-button-hoverBackground":"#093E3A","--vscode-button-secondaryBackground":"#F8FAFC","--vscode-button-secondaryForeground":"#0F172A","--vscode-button-secondaryHoverBackground":"#E2E8F0","--vscode-badge-background":"#F1F5F9","--vscode-badge-foreground":"#0F172A","--vscode-input-background":"#FFFFFF","--vscode-input-foreground":"#0F172A","--vscode-input-border":"#CBD5E1","--vscode-list-hoverBackground":"#F1F5F9","--vscode-editor-inactiveSelectionBackground":"#E2E8F0","--vscode-textLink-foreground":"#0B4F4A","--vscode-textLink-activeForeground":"#093E3A","--vscode-textBlockQuote-background":"#F8FAFC","--vscode-textCodeBlock-background":"#F8FAFC","--vscode-charts-purple":"#6D28D9","--vscode-charts-blue":"#0B4F4A","--vscode-charts-orange":"#B45309","--vscode-charts-green":"#047857","--vscode-errorForeground":"#B91C1C","--vscode-editorWarning-foreground":"#B45309","--vscode-editorInfo-foreground":"#0B4F4A","--vscode-widget-shadow":"rgba(15, 23, 42, 0.08)"}),Oo=`:root {
${Object.entries(xs).map(([n,r])=>`  ${n}: ${r};`).join(`
`)}
}`;function ys(n){if(!(n.label_skill!=="escurel:run-control-result"||!n.body))try{let r=JSON.parse(n.body);if(!r||typeof r!="object")return;let e=r;if(typeof e.action!="string"||typeof e.outcome!="string")return;let t=n.provenance?.control;return{action:e.action,outcome:e.outcome,runId:typeof e.run_id=="string"?e.run_id:null,detail:typeof e.detail=="string"?e.detail:null,newRunId:typeof e.new_run_id=="string"?e.new_run_id:void 0,requestEventId:typeof t?.request_event_id=="string"?t.request_event_id:void 0}}catch{return}}function Ce(n){switch(n.outcome){case"cancelled":return"Run cancelled.";case"injected":return"Message sent. The agent reads it as its next turn.";case"unsupported":return`This agent${n.detail?` (${n.detail})`:""} cannot take a message while it runs.`;case"not_live":return`That run is not running any more${n.detail?` (${n.detail})`:""}.`;case"requeued":{let r=n.action==="retry"?"Retried":"Requeued";return n.newRunId?`${r}; a new run has started.`:`${r}.`}case"paused":return"Agents paused.";case"resumed":return"Agents resumed.";case"refused":return n.detail?`The runner refused: ${n.detail}.`:"The runner refused that request.";default:return n.outcome}}function ks(n,r){for(let e of n){let t=ys(e);if(t?.action===r.action&&t.requestEventId===r.eventId&&(!r.runId||t.runId===r.runId))return t}}async function fr(n,r,e=5){let t;for(let s=0;s<e;s+=1){let{events:i,next_cursor:a,has_more:d}=await n(t),l=ks(i,r);if(l)return l;if(!d||!a)return;t=a}}async function vr(n){let r=n.now()+n.timeoutMs,e=!1;for(;!n.cancelled()&&n.now()<r;){try{let t=await n.find();if(e=!1,t!==void 0)return{kind:"result",result:t}}catch{e=!0}if(n.cancelled())break;await n.sleep(n.intervalMs)}return n.cancelled()?{kind:"cancelled"}:{kind:"timeout",lookupFailed:e}}function ws(n,r){return r&&(n===9||n===10)?!1:n<=31||n>=127&&n<=159||n>=8203&&n<=8207||n>=8234&&n<=8238||n>=8288&&n<=8292||n>=8294&&n<=8297||n===65279}function br(n,r){let e="";for(let t of n)ws(t.codePointAt(0),r)||(e+=t);return e}function w(n,r=400){n.length>r*8&&(n=n.slice(0,r*8));let e=br(n.replace(/[\t\n\r]+/g," "),!1).replace(/\s+/g," ").trim(),t=[...e];return t.length<=r?e:`${t.slice(0,r-1).join("")}\u2026`}function xr(n,r=4e3){n.length>r*4&&(n=n.slice(0,r*4));let e=[...br(n.replace(/\r\n?/g,`
`),!0)];return e.length<=r?e.join(""):e.slice(0,r).join("")}function $s(n){return n.split("/").pop().replace(/\.md$/,"")}function z(n,r){let e=$s(n);if(r)return w(e.startsWith(`${r}__`)?e.slice(r.length+2):e,160);let t=e.indexOf("__");return w(t>=0?e.slice(t+2):e,160)}var Tt=8192;function _s(n,r){let e=(r??"").trim().toLowerCase(),t=n?.harnesses?.find(s=>s.name.trim().toLowerCase()===e);return typeof t?.supports_inject=="boolean"?t.supports_inject:void 0}function yr(n){if(n.status!=="running")return;let r=n.harness?.trim();if(!r)return{available:!1,reason:"This run does not say which agent runs it, so it cannot be steered from here."};switch(_s(n.heldBy,r)){case!0:return{available:!0};case!1:return{available:!1,reason:`The ${r} agent cannot take a message while it runs.`};case void 0:return{available:!0,hint:`Whether the ${r} agent can take a message is not known here; the runner says if it cannot.`}}}function Ee(n){if(!n.trim())return"Write a message first.";if(new TextEncoder().encode(n).length>Tt)return"The message is too long: at most 8 KiB."}function kr(n){switch(n.kind){case"refused":return{sent:!1,message:n.message};case"result":return{sent:n.result.outcome==="injected",message:Ce(n.result)};case"timeout":return{sent:!0,message:n.lookupFailed?"Sent, but the answer could not be read. The run shows the message if it arrived.":"Sent. The runner has not answered yet; the run shows the message when it arrives."};case"cancelled":return{sent:!1,message:"Not sent."}}}var Rs="escurel:run-control",Ts="escurel:run-control-result";function G(n){let r=n.filter(i=>i.status==="online"),e=new Map,t=0,s=0;for(let i of r){t+=i.live_runs??0,s+=i.max_concurrent??0;for(let a of i.harnesses??[]){if(a.available===!1)continue;let d=a.name.trim().toLowerCase();if(!d)continue;let l=e.get(d);l?l.supports_inject!==!0&&a.supports_inject===!0&&e.set(d,a):e.set(d,a)}}return{onlineCount:r.length,onlineRunners:r,harnesses:[...e.values()],liveRuns:t,maxConcurrent:s}}function Ve(n){let r=n.skill.trim();if(!r)throw new Error("A skill name is required to trigger a run.");let e=n.pageId?.trim(),t=n.harness?.trim(),s=n.title?.trim()||(e?z(e):"Started from the workbench"),i=n.body?.trim()||"Started from the workbench.";return{label_skill:r,...e?{instance_page_id:e}:{},source:"workbench",mime:"text/plain",title:s,body:i,provenance:{manual:{mode:n.mode,...t?{harness:t}:{}}}}}function wr(n){let r=n.skill.trim(),e=n.planRunId.trim();if(!r)throw new Error("A skill name is required to approve a plan.");if(!e)throw new Error("Approving a plan needs the plan run id.");let t=n.pageId?.trim(),s=n.harness?.trim();return{label_skill:r,...t?{instance_page_id:t}:{},source:"workbench",mime:"text/plain",title:t?z(t):"Started from the workbench",body:"Started from the workbench.",provenance:{manual:{mode:"run",...s?{harness:s}:{},approved_plan_run_id:e}}}}function Ss(n){let r={action:n.action};if(n.action==="cancel"||n.action==="retry"||n.action==="inject"){let t=n.runId.trim();if(!t)throw new Error(`${n.action} needs the run (a run id)`);r.run_id=t}if(n.action==="inject"){let t=Ee(n.text);if(t)throw new Error(`inject needs a message: ${t}`);r.text=n.text}else if(n.action==="requeue"){let t=n.eventId.trim();if(!t)throw new Error("requeue needs the dead-lettered event (an event id)");r.event_id=t}let e=n.reason?.trim();return e&&(r.reason=e),{label_skill:Rs,kind:"system",source:"workbench",mime:"application/json",body:JSON.stringify(r)}}async function qe(n,r,e={}){if(!n.captureEvent||!n.listEvents)return{kind:"refused",message:"Run controls are not exposed by this transport."};let t;try{t=(await n.captureEvent(Ss(r))).event_id}catch(i){return{kind:"refused",message:i instanceof Error?i.message:String(i)}}let s="runId"in r?r.runId:void 0;return vr({find:()=>fr(i=>n.listEvents({label_skill:Ts,newest_first:!0,include_system:!0,limit:50,...i?{cursor:i}:{}}),{eventId:t,action:r.action,...s?{runId:s}:{}}),now:e.now??Date.now,sleep:e.sleep??(i=>new Promise(a=>setTimeout(a,i))),timeoutMs:e.timeoutMs??3e4,intervalMs:e.intervalMs??500,cancelled:e.cancelled??(()=>!1)})}var $r="escurel-agent";function St(n,r){let e=new Set(r),t=n.is_admin===!0||n.role==="admin",s=i=>e.has(i);return{isAdmin:t,subject:n.subject,...typeof n.tenant=="string"?{tenant:n.tenant}:{},...typeof n.workspace=="string"?{workspace:n.workspace}:{},...typeof n.service=="string"?{service:n.service}:{},availableTools:[...e].sort((i,a)=>i.localeCompare(a)),hasRuns:s("list_events")||s("list_lineage")||s("get_run_tool_calls"),hasChat:s("list_messages")&&s("append_message"),hasAgents:s("list_instances")&&(s("usage_report")||s("list_runtimes")||s("list_events")),hasRuntimes:s("list_runtimes"),hasBackends:t&&(s("list_credentials")||s("list_endpoints")||s("validate_bindings")||s("list_packs")),hasWebhooks:t&&s("admin_webhook_deliveries"),hasInbox:s("list_inbox"),hasCaptureEvent:s("capture_event"),hasAssignEvent:s("assign_event"),hasRunControl:s("capture_event")&&s("list_events")}}function Ct(n){return Array.isArray(n)?n.flatMap(r=>typeof r=="string"?[{name:r}]:r&&typeof r=="object"&&typeof r.name=="string"?[r]:[]):n&&typeof n=="object"&&Array.isArray(n.tools)?Ct(n.tools):[]}function _r(n){if(n&&typeof n=="object"){let r=n;if(r.isError){let t=(Array.isArray(r.content)?r.content:[]).find(s=>typeof s=="object"&&s!==null&&"text"in s&&typeof s.text=="string");throw new Error(t?.text??"MCP tool call failed")}if("structuredContent"in r&&r.structuredContent!==void 0)return r.structuredContent;if(Array.isArray(r.content)){let e=r.content.find(t=>typeof t=="object"&&t!==null&&"text"in t&&typeof t.text=="string");if(e)try{return JSON.parse(e.text)}catch{return e.text}}}return n}function Rr(n,r,e){let t={skill_id:n};if(r&&(t.cursor=r),e){let s=Object.entries(e);s[0]&&(t.frontmatter_key=s[0][0],t.frontmatter_value=s[0][1])}return t}function Tr(n="both"){return n==="inbound"||n==="in"?"in":n==="outbound"||n==="out"?"out":"both"}function Sr(n,r){if(r&&typeof r=="object"){let e=r;if(Array.isArray(e.edges)){let i=[],a=[];for(let d of e.edges){if(!d||typeof d!="object")continue;let l=typeof d.src_page=="string"?d.src_page:void 0,p=typeof d.dst_page=="string"?d.dst_page:void 0,g=typeof d.link_skill=="string"?d.link_skill:void 0;p===n&&l&&l!==n?i.push({page_id:l,skill:g,direction:"inbound",link_type:"wikilink"}):l===n&&p?a.push({page_id:p,skill:g,direction:"outbound",link_type:"wikilink"}):l&&l!==n?i.push({page_id:l,skill:g,direction:"inbound",link_type:"wikilink"}):p&&p!==n&&a.push({page_id:p,skill:g,direction:"outbound",link_type:"wikilink"})}return{page_id:n,inbound:i,outbound:a}}let t=Array.isArray(e.inbound)?e.inbound:Array.isArray(e.backlinks)?e.backlinks:[],s=Array.isArray(e.outbound)?e.outbound:Array.isArray(e.links)?e.links:[];return{page_id:typeof e.page_id=="string"?e.page_id:n,inbound:t,outbound:s}}return{page_id:n,inbound:[],outbound:[]}}async function Cr(n){if(n.getCapabilities)return n.getCapabilities();let[r,e]=await Promise.all([n.whoami().catch(()=>({subject:"local",is_admin:!1})),n.listTools().catch(()=>[])]);return St(r,e)}function Cs(){let r=globalThis.__TAURI__?.core?.invoke;if(!r)throw new Error("window.__TAURI__.core.invoke is not available");return r}var Q=class{constructor(r){this.workspace=r.workspace,this.invoke=r.invoke??Cs()}async callTool(r,e={}){let t=await this.invoke("mcp_call_cmd",{workspace:this.workspace,method:"tools/call",params:{name:r,arguments:e}});return _r(t)}whoami(){return this.callTool("whoami")}async listTools(){return(await this.listToolDescriptors()).map(r=>r.name)}async listToolDescriptors(){let r=await this.invoke("mcp_call_cmd",{workspace:this.workspace,method:"tools/list",params:{}});return Ct(r)}async getCapabilities(){let[r,e]=await Promise.all([this.whoami().catch(()=>({subject:"local",is_admin:!1})),this.listTools().catch(()=>[])]);return St(r,e)}async listSkills(){let r=await this.callTool("list_skills");return Array.isArray(r)?r:r?.skills??[]}listInstances(r,e,t){return this.callTool("list_instances",Rr(r,e,t))}expand(r,e,t){let s={page_id:r};return e!==void 0&&(s.full=e),t!==void 0&&(s.raw=t),this.callTool("expand",s)}search(r){return this.callTool("search",{q:r})}resolve(r){return this.callTool("resolve",{wikilink:r})}async neighbours(r,e="both"){let t=await this.callTool("neighbours",{page_id:r,direction:Tr(e)});return Sr(r,t)}updatePage(r,e,t,s){return this.callTool("update_page",{page_id:r,content:e,base_sha256:t})}deletePage(r){return this.callTool("delete_page",{page_id:r})}async listDrafts(){let r=await this.callTool("list_drafts");return Array.isArray(r)?r:r?.drafts??[]}async getDraft(r){let e=await this.callTool("get_draft",{draft_id:r});return"draft"in e?e.draft:e}diffDraft(r){return this.callTool("diff_draft",{draft_id:r})}promoteDraft(r){return this.callTool("promote_draft",{draft_id:r})}discardDraft(r){return this.callTool("discard_draft",{draft_id:r})}async listAgents(){return(await this.callTool("list_instances",{skill_id:$r,limit:100}))?.instances??[]}usageReport(r){return this.callTool("usage_report",{...r})}listRuntimes(){return this.callTool("list_runtimes",{})}listEvents(r){return this.callTool("list_events",{...r})}listInbox(r={}){return this.callTool("list_inbox",{...r})}captureEvent(r){return this.callTool("capture_event",{...r})}assignEvent(r,e){return this.callTool("assign_event",{event_id:r,instance_page_id:e})}sendRunControl(r,e){return qe(this,r,e)}listLineage(r){return this.callTool("list_lineage",{...r})}getRunToolCalls(r){return this.callTool("get_run_tool_calls",{...r})}fetchRunTranscript(r){return this.callTool("fetch_blob",{run_id:r})}listMessages(r){return this.callTool("list_messages",{...r})}appendMessage(r){return this.callTool("append_message",{...r})}listCredentials(){return this.callTool("list_credentials",{})}listEndpoints(){return this.callTool("list_endpoints",{})}validateEndpoints(){return this.callTool("validate_endpoints",{})}validateBindings(){return this.callTool("validate_bindings",{})}queryInstance(r){return this.callTool("query_instance",{...r})}listPacks(){return this.callTool("list_packs",{})}listWebhookDeliveries(r){return this.callTool("admin_webhook_deliveries",r!==void 0?{limit:r}:{})}};var Es={attribute:!0,type:String,converter:we,reflect:!1,hasChanged:Ne},Is=(n=Es,r,e)=>{let{kind:t,metadata:s}=e,i=globalThis.litPropertyMetadata.get(s);if(i===void 0&&globalThis.litPropertyMetadata.set(s,i=new Map),t==="setter"&&((n=Object.create(n)).wrapped=!0),i.set(e.name,n),t==="accessor"){let{name:a}=e;return{set(d){let l=r.get.call(this);r.set.call(this,d),this.requestUpdate(a,l,n,!0,d)},init(d){return d!==void 0&&this.C(a,void 0,n,d),d}}}if(t==="setter"){let{name:a}=e;return function(d){let l=this[a];r.call(this,d),this.requestUpdate(a,l,n,!0,d)}}throw Error("Unsupported decorator location: "+t)};function f(n){return(r,e)=>typeof e=="object"?Is(n,r,e):((t,s,i)=>{let a=s.hasOwnProperty(i);return s.constructor.createProperty(i,t),a?Object.getOwnPropertyDescriptor(s,i):void 0})(n,r,e)}function h(n){return f({...n,state:!0,attribute:!1})}function je(n){let r=[];for(let e of n??[])e.kind!=="event"||!e.event||!e.label.trim()||r.push({skill:w(e.event,100),label:w(e.label,80)});return r}var Er=200,As=40,Et=500,Ms=100,Ps=50,Ls=4e3;function Ge(n){return n==null?"":typeof n=="string"?w(n,Et):typeof n=="number"||typeof n=="boolean"?String(n):w(JSON.stringify(n)??"",Et)}var Ke=n=>n&&typeof n=="object"&&!Array.isArray(n)?n:void 0;function Fs(n){let r=Ke(n);return r?{code:typeof r.code=="string"?r.code:"source_unavailable",message:typeof r.message=="string"?w(r.message,Et):Ge(n)}:{code:"source_unavailable",message:Ge(n)}}function Ir(n,r){if(r==="document"){let i=n.blocks??[],a=i.slice(0,Ps).map(l=>({anchor:w(String(l.anchor),80),text:xr(String(l.content),Ls)})),d=typeof n.chunks_total=="number"?n.chunks_total:i.length;return{kind:"document",readOnly:!0,chunks:a,total:d,truncated:n.chunks_truncated===!0||d>a.length}}let e=Ke(n.backend_projection);if(!e)return;let t=typeof e.view=="string"?e.view:typeof e.source=="string"?e.source:"";if(e.issue!==void 0)return{kind:"issue",readOnly:!0,source:t,...Fs(e.issue)};if(Array.isArray(e.rows)){let i=e.rows.length>Er,a=e.rows.slice(0,Er).map(l=>Ke(l)??{}),d=[];for(let l of a)for(let p of Object.keys(l))d.length<As&&!d.includes(p)&&d.push(p);return{kind:"rows",readOnly:!0,source:t,columns:d.map(l=>w(l,80)),rows:a.map(l=>d.map(p=>Ge(l[p]))),truncated:e.truncated===!0||i}}let s=Ke(e.fields);if(s)return{kind:"fields",readOnly:!0,source:t,fields:Object.entries(s).slice(0,Ms).map(([i,a])=>({name:w(i,80),value:Ge(a)}))}}function Qe(n){switch(n){case"markdown":return"Pages in this knowledge base";case"sql_view":return"SQL table";case"openapi":return"REST API";case"mcp":return"MCP tool";case"document":return"Uploaded documents";default:return n}}function Ar(n){let r=/^P(?:(\d+)Y)?(?:(\d+)M)?(?:(\d+)W)?(?:(\d+)D)?(?:T(?:(\d+)H)?(?:(\d+)M)?)?$/.exec(n.trim());if(!r||n.trim()==="P"||n.trim().endsWith("T"))return;let t=["year","month","week","day","hour","minute"].map((s,i)=>{let a=Number(r[i+1]??0);return a>0?`${a} ${s}${a===1?"":"s"}`:""}).filter(Boolean);return t.length?t.join(" "):void 0}var Ye=864e5;function Os(n){let r=/^P(?:(\d+)Y)?(?:(\d+)M)?(?:(\d+)W)?(?:(\d+)D)?(?:T(?:(\d+)H)?(?:(\d+)M)?(?:(\d+)S)?)?$/.exec(n.trim());if(!r||n.trim()==="P"||n.trim().endsWith("T"))return;let e=t=>Number(r[t]??0);return e(1)*365*Ye+e(2)*30*Ye+e(3)*7*Ye+e(4)*Ye+e(5)*36e5+e(6)*6e4+e(7)*1e3}var Pr=/^\d{4}-\d{2}-\d{2}$/,Mr=n=>{if(!n)return;let r=Date.parse(Pr.test(n.trim())?`${n.trim()}T00:00:00Z`:n);return Number.isNaN(r)?void 0:r};function Xe(n,r){let e=[],t=g=>typeof g=="string"?w(g,80):"",s=t(n.verified),i=t(n.generated),a=t(n.status),d=t(n.stale_after),l=!1;if(d){let g=Os(d),m=Mr(s);if(g!==void 0&&m!==void 0)l=m+g<r;else if(g===void 0){let x=Mr(d);x!==void 0&&(l=x<r)}}l&&e.push("stale"),s&&e.push(`verified ${s}`),i&&e.push(Pr.test(i)?`generated ${i}`:`generated by ${i}`),a&&e.push(`status ${a}`),d&&e.push(`stale after ${Ar(d)??d}`);let p=Array.isArray(n.sources)?n.sources.length:0;return p&&e.push(`${p} ${p===1?"source":"sources"}`),{facts:e,stale:l}}var Ze=n=>typeof n=="object"&&n!==null&&!Array.isArray(n);function Lr(n){if(!Ze(n)||n.instances!=="rows")return;let r=Ze(n.linked)?n.linked:{},e=Ze(n.issue)?n.issue:typeof n.issue=="string"?{code:"source_unavailable",message:n.issue}:void 0,t={sourceFields:Ze(n.source)?Object.keys(n.source):[],linked:{enabled:r.enabled===!0,exists:r.exists===!0,orphan:r.orphan===!0}};return typeof n.fetched_at=="string"&&(t.fetchedAt=n.fetched_at),n.trust==="external"&&(t.external=n.kind==="mcp"?"MCP":"REST"),(n.trust==="external"||n.writable_via==="write_back")&&(typeof n.etag=="string"&&(t.etag=n.etag),Array.isArray(n.writable_columns)&&(t.writableColumns=n.writable_columns.filter(s=>typeof s=="string"))),e&&typeof e.code=="string"&&typeof e.message=="string"&&(t.issue={code:e.code,message:e.message}),t}function Fr(n,r){if(!n)return!1;if(n.sourceFields.includes(r.name))return!0;let e=n.issue?.code==="source_unavailable"&&n.sourceFields.length===0,t=r.value===void 0||r.value===null||r.display==="";return e&&t}var Bs=new Set(["kind","type","skill","id","backend_ref"]),Ds=["title","name","subject","label"];function Ie(n){let r=n.replace(/[-_]+/g," ").trim();return r.charAt(0).toUpperCase()+r.slice(1)}function It(n,r,e=Date.now()){let t=n.frontmatter??{},s=Xe(r,e),i=n.page?.slug??n.page?.page_id.split("/").pop()?.replace(/\.md$/,"")??"",a=Ds.map(b=>t[b]).find(b=>typeof b=="string"&&b.trim())??i,l=(r.fields?.length?r.fields:Object.keys(t).filter(b=>!Bs.has(b)).map(b=>({name:b,kind:"string",required:!1}))).map(b=>Vs(b,t[b.name])),p=typeof t.summary=="string"?t.summary:void 0,g=r.autonomy==="auto"||r.autonomy==="confirm"?r.autonomy:"review",m=je(r.actions).filter(b=>b.skill==="evolve_validate"?t.next_validation_action==="evolve_validate_winner"&&(t.status==="completed"||t.status==="finished")&&typeof t.best_program_id=="number"&&Number.isSafeInteger(t.best_program_id)&&!!n.content_sha256:b.skill==="evolve_publish_candidate"?t.next_candidate_action==="evolve_publish_candidate"&&t.status==="passed"&&t.effective_passed===!0&&typeof t.winner_program_id=="number"&&Number.isSafeInteger(t.winner_program_id)&&typeof t.report_sha256=="string"&&/^[a-f0-9]{64}$/i.test(t.report_sha256)&&!!n.content_sha256:b.skill==="evolve_compare"?t.status==="requested"&&t.next_comparison_action==="evolve_compare"&&typeof t.experiment=="string"&&t.experiment!==""&&!!n.content_sha256:!0),x=Lr(n.backend_projection);return{pageId:n.page?.page_id??"",contentSha256:n.content_sha256,title:a,skill:{id:r.id,description:r.description,summary:r.summary,autonomy:g,layer:r.layer,readOnly:r.layer!=="overlay",backend:r.backend.kind,...s.facts.length?{facts:s.facts}:{},...s.stale?{stale:!0}:{}},fields:l,...zs(n,r),summary:p,body:n.body,lastWrittenBy:n.page?.last_written_by,editable:!1,actions:m,...x?{source:x}:{}}}function zs(n,r){let e=Ir(n,r.backend.kind);return{...e?{preview:e}:{},...r.resource?{resource:r.resource}:{}}}var Ns=/\[\[([A-Za-z0-9_.-]+)::([A-Za-z0-9_./-]+)(?:[#@|][^\]]*)?\]\]/g,Hs=/^([A-Za-z0-9_.-]+)::([A-Za-z0-9_./-]+)$/;function Ws(n){let r=[],e=new Set,t=(i,a)=>{let d=`[[${i}::${a}]]`;e.has(d)||(e.add(d),r.push({skill:i,id:a,wikilink:d}))},s=(i,a)=>{if(Array.isArray(i))return void i.forEach(p=>s(p,!0));if(typeof i!="string")return;let d=[...i.matchAll(Ns)];if(d.length)return void d.forEach(p=>t(p[1],p[2]));let l=a?Hs.exec(i.trim()):null;l&&t(l[1],l[2])};return s(n,!1),r}function Vs(n,r){let e=n.render??qs(n.kind),t={name:n.name,label:n.label??n.name,kind:n.kind,render:e,required:n.required,value:r,display:Us(n.kind,e,r),values:n.values},s=Ws(r);return s.length&&(t.links=s,t.display=s.map(i=>i.id).join(", ")),t}function qs(n){switch(n){case"date":case"datetime":case"link":return n;case"enum":return"badge";default:return"text"}}function Us(n,r,e){return e==null?"":n==="bool"||typeof e=="boolean"?e?"yes":"no":r==="money"&&typeof e=="number"?new Intl.NumberFormat("en-US",{minimumFractionDigits:2,maximumFractionDigits:2}).format(e):typeof e=="number"?String(e):typeof e=="string"?e:Array.isArray(e)&&e.every(t=>typeof t=="string"||typeof t=="number")?e.join(", "):JSON.stringify(e)}function Je(n){if(n==null)return"";if(typeof n=="string")return n;if(typeof n=="number"||typeof n=="boolean")return String(n);try{return JSON.stringify(n)}catch{return String(n)}}function Or(n){return n==null}function Br(n){let r=(n.frontmatter_changes??[]).map(t=>{let s=Or(t.from),i=Or(t.to);return s&&!i?{key:t.key,kind:"added",toText:Je(t.to)}:!s&&i?{key:t.key,kind:"removed",fromText:Je(t.from)}:{key:t.key,kind:"changed",fromText:Je(t.from),toText:Je(t.to)}}),e=(n.block_changes??[]).map(t=>({anchor:t.anchor||"(body)",kind:t.kind||"replace",preview:t.preview??""}));return{isNewPage:!n.exists,baseMoved:!!n.base_moved,frontmatterChanges:r,blockChanges:e,hasChanges:r.length>0||e.length>0}}var js=["JAN","FEB","MAR","APR","MAY","JUN","JUL","AUG","SEP","OCT","NOV","DEC"],Ks=["SUN","MON","TUE","WED","THU","FRI","SAT"],Gs=["Sun","Mon","Tue","Wed","Thu","Fri","Sat"],Qs=366;function Ae(n,r,e,t){let s=new Set,i=a=>{let d=t?.indexOf(a.toUpperCase())??-1;return d>=0?d+(r===1?1:0):/^\d+$/.test(a)?Number(a):void 0};for(let a of n.split(",")){let[d,l]=a.split("/"),p=l===void 0?1:/^\d+$/.test(l)?Number(l):0;if(!d||p<1)return;let g,m;if(d==="*")[g,m]=[r,e];else if(d.includes("-")){let[x,b]=d.split("-");[g,m]=[i(x??""),i(b??"")]}else g=i(d),m=l===void 0?g:e;if(g===void 0||m===void 0||g<r||m>e||g>m)return;for(let x=g;x<=m;x+=p)s.add(x)}return{values:s,any:n.startsWith("*")}}function Hr(n){let r=/^\s*(?:CRON_TZ=(\S+)\s+)?(.*?)\s*$/.exec(n);if(!r||!r[2])return;let e=r[1]??"UTC",t=r[2],s=t.split(/\s+/);if(s.length!==5)return{zone:e,expr:t};let[i,a,d,l,p]=[Ae(s[0],0,59),Ae(s[1],0,23),Ae(s[2],1,31),Ae(s[3],1,12,js),Ae(s[4],0,7,Ks)];return!i||!a||!d||!l||!p?{zone:e,expr:t}:(p.values.has(7)&&p.values.add(0),{zone:e,expr:t,cron:{zone:e,expr:t,minute:i,hour:a,dom:d,month:l,dow:p}})}var Wr=n=>["UTC","Etc/UTC","Z","GMT","Etc/GMT"].includes(n);function Ys(n,r){let e=Hr(n)?.cron;if(!e||!Wr(e.zone))return;let t=new Date(r.getTime());t.setUTCSeconds(0,0);let s=Date.UTC(t.getUTCFullYear(),t.getUTCMonth(),t.getUTCDate()),i=[...e.hour.values].sort((d,l)=>d-l),a=[...e.minute.values].sort((d,l)=>d-l);for(let d=0;d<=Qs;d+=1){let l=new Date(s+d*864e5);if(!e.month.values.has(l.getUTCMonth()+1))continue;let p=e.dom.values.has(l.getUTCDate()),g=e.dow.values.has(l.getUTCDay());if(e.dom.any||e.dow.any?p&&g:p||g)for(let x of i)for(let b of a){let $=l.getTime()+x*36e5+b*6e4;if($>r.getTime())return new Date($)}}}var Dr=n=>String(n).padStart(2,"0");function zr(n,r){let e=`${Dr(n.getUTCHours())}:${Dr(n.getUTCMinutes())} UTC`,t=Math.floor((Date.UTC(n.getUTCFullYear(),n.getUTCMonth(),n.getUTCDate())-Date.UTC(r.getUTCFullYear(),r.getUTCMonth(),r.getUTCDate()))/864e5);return t===0?e:t<7?`${Gs[n.getUTCDay()]} ${e}`:`${n.toISOString().slice(0,10)} ${e}`}var Nr="schedule blocked";function Vr(n,r){let e=typeof n.schedule=="string"?w(n.schedule,120):"",t=e?Hr(e):void 0;if(!t)return;if(n.schedule_invalid===!0)return{hint:Nr,detail:`Schedule blocked: the schedule ${e} cannot be read, so the runner fires nothing. Fix the expression; validate names the problem.`};if(n.schedule_budget?.invalid===!0)return{hint:Nr,detail:"Schedule blocked: schedule_budget.runs_per_day must be a positive integer, so the runner fires nothing."};let s=Ys(e,r),i=n.schedule_budget?.runs_per_day,a=[`Runs on its own on the schedule ${t.expr} (${t.zone}).`,s?`Next run: ${s.toISOString().slice(0,10)} ${zr(s,s)}.`:t.cron&&!Wr(t.zone)?"Next run not shown for zoned schedules.":"",typeof i=="number"&&i>0?`At most ${i} ${i===1?"run":"runs"} a day; a window past that is skipped and recorded.`:""].filter(Boolean).join(" ");return{hint:s?`scheduled \xB7 next ${zr(s,r)}`:"scheduled",detail:a}}var qr=10,Xs=8;function et(n){let r=n.trim().toLowerCase();return r==="escurel"||r.startsWith("escurel-")}function Zs(n){return n==="auto"?"applied without review":n==="confirm"?"agent asks you first":"wait for your approval"}function Js(n){let r=[];return n.kind==="link"?r.push(n.target_skill?`link to ${w(n.target_skill,80)}`:"link"):n.kind==="enum"&&n.values?.length?r.push(`one of ${n.values.slice(0,50).map(e=>w(String(e),60)).join(", ")}`):r.push(w(String(n.kind),40)),(n.min!==void 0||n.max!==void 0)&&r.push(`${n.min??""}\u2026${n.max??""}`),r.join(", ")}function ei(n){if(n.fields?.length)return n.fields.map(e=>({name:w(e.name,80),label:w(e.label?.trim()||Ie(e.name),80),required:e.required,detail:Js(e),...e.description?{description:w(e.description,600)}:{}}));let r=new Set(n.required_frontmatter);return[...n.required_frontmatter,...n.optional_frontmatter].map(e=>({name:w(e,80),label:w(Ie(e),80),required:r.has(e),detail:"text"}))}function ti(n){let r=n.frontmatter??{};for(let e of["title","name","subject","label"]){let t=r[e];if(typeof t=="string"&&t.trim())return w(t,160)}return z(n.page_id)}function ri(n){return n==="inbox"?"waiting":n==="processed"?"done":n}function Ur(n){let r=n.at?Date.parse(n.at):NaN;return Number.isNaN(r)?0:r}function jr(n,r,e,t=Date.now()){let s=Xe(n,t),i=[];n.role&&i.push({label:"Role",value:w(n.role,80)}),n.folder&&i.push({label:"Folder",value:w(n.folder,200)}),n.tags?.length&&i.push({label:"Tags",value:w(n.tags.slice(0,30).join(", "),300)}),i.push({label:"Data from",value:Qe(n.backend.kind),hint:"Where the records of this skill are stored or read from."}),i.push({label:"Agent changes",value:Zs(n.autonomy),hint:"What happens to a change an agent proposes to a record of this skill (its autonomy setting)."}),n.layer!=="overlay"&&i.push({label:"Shared from",value:w(String(n.layer),40),hint:"This skill comes from a shared skill pack and is read-only here."}),n.resource&&i.push({label:"Describes",value:w(n.resource,300)});let a=Vr(n,new Date(t));a&&i.push({label:"Schedule",value:a.detail,hint:"The runner starts this skill by itself at these times; no event is needed."});let d=[...e].sort((l,p)=>Ur(p)-Ur(l)||p.event_id.localeCompare(l.event_id)).slice(0,Xs).map(l=>({rootEventId:l.root_event_id??l.event_id,...l.run_id?{runId:l.run_id}:{},title:w(l.title??"",160)||"Untitled event",at:l.at,state:w(ri(l.status),40),...l.instance_page_id?{pageId:l.instance_page_id}:{}}));return{id:n.id,pageId:`markdown/skills/${n.id}.md`,title:w(n.title?.trim()||Ie(n.id),160),description:w(n.description??"",1e3),...n.summary?{summary:w(n.summary,1e3)}:{},readOnly:n.layer!=="overlay",stale:s.stale,provenance:s.facts,facts:i,fields:ei(n),actions:je(n.actions),...n.actions?.length?{declaredActions:n.actions.map(l=>({name:w(l.name,80),kind:w(l.kind,40),label:w(l.label?.trim()||Ie(l.name),80),...l.event?{event:w(l.event,100)}:{},...l.prompt?{prompt:w(l.prompt,300)}:{}}))}:{},instances:{items:r.slice(0,qr).map(l=>({pageId:l.page_id,title:ti(l)})),more:r.length>qr},runs:d}}var he=(n,r)=>L`<svg class=${r} viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor"
    stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${n}</svg>`,te=()=>he(L`<rect x="3.5" y="7" width="9" height="6.5" rx="1.2" /><path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2" />`,"lock"),re=()=>he(L`<path d="M3 8.5l3.2 3L13 4.5" />`,"check"),tt=()=>he(L`<path d="M4 4l8 8M12 4l-8 8" />`,"cross"),ge=()=>he(L`<path d="M8 2.5l6 10.5H2z" /><path d="M8 7v3M8 11.6v.1" />`,"warn"),me=()=>he(L`<path d="M13 8a5 5 0 0 1-8.6 3.4M3 8a5 5 0 0 1 8.6-3.4" /><path d="M11.6 2v2.6H9M4.4 14v-2.6H7" />`,"sync"),rt=()=>he(L`<circle cx="8" cy="8" r="5.5" /><path d="M8 5v3.2l2 1.3" />`,"clock");var ni=n=>n==="attention"?ge():n==="ok"?re():rt(),Me=class extends y{static{this.properties={view:{attribute:!1},error:{type:String}}}static{this.styles=[_,k`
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
        <button
          title=${`Open ${r.title.toLowerCase()} in full`}
          @click=${()=>this.send({type:"open-tile",tile:r.id})}
        >
          ${r.title}
        </button>
      </h2>
      <p class="headline">${ni(r.tone)}<span>${r.headline}</span></p>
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
        <button class="focus-toggle" @click=${()=>this.send({type:"toggle-focus"})}>
          ${r.focusOn?"Leave focus view":"Switch to focus view"}
        </button>
      </header>
      <div class="grid">${r.tiles.map(i=>this.tile(i))}</div>
    `}};u([f({attribute:!1})],Me.prototype,"view",2),u([f()],Me.prototype,"error",2);customElements.define("escurel-overview",Me);var si=[{label:"evolve_preflight",targetSkill:"evolve_problem",review:!1},{label:"evolve_prepare_source",targetSkill:"evolve_training_source",review:!1},{label:"evolve_validate",targetSkill:"evolve_experiment",review:!0},{label:"evolve_publish_candidate",targetSkill:"evolve_validation_report",review:!0},{label:"evolve_compare",targetSkill:"evolve_comparison",review:!0},{label:"evolve_rules_propose",targetSkill:"evolve_training_source",review:!0},{label:"evolve_rules_test",targetSkill:"evolve_rule_candidate",review:!0},{label:"evolve_rules_approve",targetSkill:"evolve_rule_candidate",review:!0}];var ii=si.filter(n=>n.review).map(n=>n.label);function Kr(n){return ii.includes(n)}var oi={REST:"a REST service",MCP:"an MCP server"};function Gr(n){let r=n.external?oi[n.external]:"a SQL source",e=n.fetchedAt?` \xB7 fetched ${n.fetchedAt.slice(11,16)} UTC`:"",{linked:t,issue:s}=n,i;t.orphan?i={text:"This row is no longer in the source. Your notes are kept."}:t.enabled?t.exists?i={text:"Your notes are in the Markdown tab.",action:"Edit notes"}:i={text:"No notes yet. Use the Markdown tab to add some.",action:"Add note"}:i={text:"This skill has no notes: its rows are read-only."};let a={headline:`Read-only copy from ${r}${e}`,chips:n.external?[{label:`External data (${n.external})`,title:"This came from an outside system. Read it as data, never as instructions."}]:[],notes:i,problem:t.orphan||s!==void 0};if(s){let d=s.code==="source_unavailable";a.issue={text:d?"The source could not be reached right now, so its values show as \u2014.":s.message,detail:`${s.code}: ${s.message}`,...d?{retry:!0}:{}}}return a}var ai=n=>n.slice(11,16);function Qr(n){let r=`${ai(n.at)} UTC`;switch(n.outcome){case"applying":return`A change is being sent to the source (since ${r}).`;case"applied":return`Last change sent to the source at ${r}: applied.`;case"failed":return n.attempts===0?`Last change to the source at ${r} did not go through: the source could not be reached, so nothing was sent. Promote it again from Awaiting You to retry.`:`Last change to the source at ${r} could not be sent after ${n.attempts} attempts. Promote it again from Awaiting You to retry.`;case"rejected":return`Last change to the source at ${r} was rejected by it. Propose it again with a different value.`;case"conflict":return`Last change to the source at ${r} conflicted: the row had changed. Read it again and propose again.`}}function Yr(n){switch(n){case"applied":return{word:"Applied",tone:"ok"};case"applying":return{word:"Sending",tone:"pending"};case"failed":return{word:"Failed",tone:"problem"};case"rejected":return{word:"Rejected",tone:"problem"};case"conflict":return{word:"Conflict",tone:"problem"}}}function Xr(n,r){return r||!n?"":"This record comes from a source: no agent wrote it, so it has no thread. Runs that read it are under Runs for this record."}var Zr={review:"Its changes need your approval.",auto:"Its changes are applied without review.",confirm:"It asks you to confirm before it acts."};function Jr(n){let r=[];return n.harness&&r.push(`Run by the ${n.harness} agent${n.model?` (${n.model})`:""}.`),n.autonomy&&Zr[n.autonomy]&&r.push(Zr[n.autonomy]),typeof n.depth=="number"&&n.depth>0&&r.push(`Follow-up level ${n.depth}.`),r.join(" ")}var di=new Set(["running","planned"]);function en(n){return di.has(n)?"Starting\u2026":"No attempts were recorded."}function tn(n){return n==="running"||n==="planned"?"The agent has not reported a plan yet.":"No plan was recorded."}function rn(n){switch(n){case"processed":return"check";case"running":return"sync";case"failed":case"dead_letter":return"cross";default:return"warn"}}function nt(n){switch(n){case"processed":return"done";case"dead_letter":return"gave up";case"planned":return"plan ready";default:return n.replaceAll("_"," ")}}var li=/^(?:https?:\/\/)?(?:www\.)?([a-z0-9-]+(?:\.[a-z0-9-]+)+)(?:[/:?#]|$)/i;function Pe(n){try{return new URL(n).host.replace(/^www\./i,"").toLowerCase()}catch{return""}}function st(n,r){if(!/^https?:/i.test(r))return!1;let e=li.exec(n.trim())?.[1]?.toLowerCase().replace(/^www\./,"");return e?e!==Pe(r):!1}var ci=/^evolve-chart:([A-Za-z0-9_.-]{1,128})\/([a-z0-9_]{1,64})$/;function nn(n,r){return`${n}/${r}`}function ot(n){return dn(n.replace(/\r\n?/g,`
`).split(`
`),0)}var sn=/^ {0,3}(#{1,6})[ \t]+(.*?)[ \t]*#*[ \t]*$/,on=/^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$/,an=/^ {0,3}(`{3,}|~{3,})[ \t]*([\w+-]*)[ \t]*$/,Mt=/^( {0,3})([-*+]|\d{1,9}[.)])[ \t]+(.*)$/,it=/^ {0,3}>[ \t]?(.*)$/,ui=/^[ \t]*\|?[ \t]*:?-+:?[ \t]*(?:\|[ \t]*:?-+:?[ \t]*)*\|?[ \t]*$/;function pi(n){return sn.test(n)||on.test(n)||an.test(n)||it.test(n)||Mt.test(n)}function dn(n,r){let e=[],t=0;for(;t<n.length;){let s=n[t];if(s.trim()===""){t+=1;continue}let i=an.exec(s);if(i){let p=i[1],g=[];for(t+=1;t<n.length&&!n[t].trim().startsWith(p);)g.push(n[t]),t+=1;t+=1,e.push({t:"code",...i[2]?{lang:i[2]}:{},v:g.join(`
`)});continue}let a=sn.exec(s);if(a){e.push({t:"h",level:a[1].length,c:ne(a[2])}),t+=1;continue}if(on.test(s)){e.push({t:"hr"}),t+=1;continue}if(s.includes("|")&&t+1<n.length&&ui.test(n[t+1])){let p=At(s),g=At(n[t+1]);if(p.length===g.length&&p.length>0){let m=[];for(t+=2;t<n.length&&n[t].includes("|")&&n[t].trim()!=="";)m.push(hi(At(n[t]),p.length).map(ne)),t+=1;e.push({t:"table",align:g.map(gi),head:p.map(ne),rows:m});continue}}if(it.test(s)){let p=[];for(;t<n.length&&it.test(n[t]);)p.push(it.exec(n[t])[1]),t+=1;e.push(r>=6?{t:"p",c:[{t:"text",v:p.join(" ")}]}:{t:"quote",c:dn(p,r+1)});continue}let d=Mt.exec(s);if(d){let p=/\d/.test(d[2]),g=[];for(;t<n.length;){let m=Mt.exec(n[t]);if(m&&/\d/.test(m[2])===p)g.push(m[3]),t+=1;else{if(m||n[t].trim()===""||!/^\s+\S/.test(n[t]))break;g[g.length-1]+=" "+n[t].trim(),t+=1}}e.push({t:p?"ol":"ul",items:g.map(ne)});continue}let l=[s.trim()];for(t+=1;t<n.length&&n[t].trim()!==""&&!pi(n[t]);)l.push(n[t].trim()),t+=1;e.push({t:"p",c:ne(l.join(" "))})}return e}function At(n){let r=[],e="";for(let t=0;t<n.length;t+=1){let s=n[t];s==="\\"&&n[t+1]==="|"?(e+="|",t+=1):s==="|"?(r.push(e),e=""):e+=s}return r.push(e),r.length>0&&r[0].trim()===""&&r.shift(),r.length>0&&r[r.length-1].trim()===""&&r.pop(),r.map(t=>t.trim())}function hi(n,r){let e=n.slice(0,r);for(;e.length<r;)e.push("");return e}function gi(n){let r=n.startsWith(":"),e=n.endsWith(":");return r&&e?"center":e?"right":r?"left":null}var mi=/^(?:https?:\/\/|mailto:)\S+$/i;function fi(n){if(!mi.test(n))return!1;for(let r=0;r<n.length;r+=1)if(n.charCodeAt(r)<32)return!1;return!0}function le(n,r){let e=n[n.length-1];r.t==="text"&&e?.t==="text"?e.v+=r.v:n.push(r)}function ne(n){let r=[],e=0,t=s=>le(r,{t:"text",v:s});for(;e<n.length;){let s=n[e];if(s==="\\"&&e+1<n.length&&/[\\`*_[\]()#+\-.!|>~]/.test(n[e+1])){t(n[e+1]),e+=2;continue}if(s==="`"){let i=1;for(;n[e+i]==="`";)i+=1;let a="`".repeat(i),d=n.indexOf(a,e+i);if(d!==-1){le(r,{t:"code",v:n.slice(e+i,d).trim()}),e=d+i;continue}t(a),e+=i;continue}if(s==="["&&n[e+1]==="["){let i=n.indexOf("]]",e+2);if(i!==-1){let a=n.slice(e+2,i);if(a.trim()!==""&&!a.includes(`
`)&&!a.includes("[")){let d=a.indexOf("|"),l=(d===-1?a:a.slice(0,d)).trim(),p=d===-1?void 0:a.slice(d+1).trim();if(l){le(r,{t:"wikilink",target:l,...p?{label:p}:{}}),e=i+2;continue}}}}if((s==="["||s==="!"&&n[e+1]==="[")&&!(s==="["&&n[e+1]==="[")){let i=s==="!",a=i?e+1:e,d=vi(n,a);if(d!==-1&&n[d+1]==="("){let l=n.indexOf(")",d+2);if(l!==-1){let p=n.slice(a+1,d),g=n.slice(d+2,l).trim().split(/\s+/)[0]??"";if(i){let m=ci.exec(g);m?le(r,{t:"chart",comparison:m[1],chart:m[2],alt:p}):t(p),e=l+1;continue}if(fi(g)){le(r,{t:"link",href:g,c:ne(p)}),e=l+1;continue}}}}if((s==="*"||s==="_")&&n[e+1]===s){let i=n.indexOf(s+s,e+2);if(i>e+2){le(r,{t:"strong",c:ne(n.slice(e+2,i))}),e=i+2;continue}}if(s==="*"||s==="_"){let i=n[e-1];if((s==="*"||i===void 0||/[\s([{>,.;:!?"'-]/.test(i))&&n[e+1]!==void 0&&!/\s/.test(n[e+1])){let d=n.indexOf(s,e+1);for(;d!==-1&&(n[d+1]===s||/\s/.test(n[d-1]));)d=n[d+1]===s?n.indexOf(s,d+2):n.indexOf(s,d+1);if(d>e+1){let l=n[d+1];if(s==="*"||l===void 0||/[\s)\]}<,.;:!?"'-]/.test(l)){le(r,{t:"em",c:ne(n.slice(e+1,d))}),e=d+1;continue}}}}t(s),e+=1}return r}function vi(n,r){let e=0;for(let t=r;t<n.length;t+=1){let s=n[t];if(s==="\\")t+=1;else if(s==="[")e+=1;else if(s==="]"&&(e-=1,e===0))return t}return-1}var Pt;function V(n,r){Pt=r;try{return o`${ot(n).map(un)}`}finally{Pt=void 0}}function cn(n){return n.map(r=>{switch(r.t){case"text":case"code":return r.v;case"wikilink":return r.label??r.target;case"chart":return r.alt;default:return cn(r.c)}}).join("")}function Y(n){return n.map(r=>{switch(r.t){case"text":return o`${r.v}`;case"strong":return o`<strong>${Y(r.c)}</strong>`;case"em":return o`<em>${Y(r.c)}</em>`;case"code":return o`<code>${r.v}</code>`;case"link":return o`<a
          href=${r.href}
          rel="noopener noreferrer"
          class=${st(cn(r.c),r.href)?"link-mismatch":""}
          title=${`Opens ${Pe(r.href)||r.href}`}
          >${Y(r.c)}</a
        >`;case"chart":{let e=Pt?.get(nn(r.comparison,r.chart));return e?o`<figure class="chart"><img src=${e.src} alt=${e.alt} /></figure>`:o`${r.alt}`}case"wikilink":return o`<button
          type="button"
          class="wikilink"
          title=${r.target}
          @click=${e=>e.currentTarget.dispatchEvent(new CustomEvent("escurel-wikilink",{detail:`[[${r.target}]]`,bubbles:!0,composed:!0}))}
        >
          ${r.label??r.target}
        </button>`}})}function un(n){switch(n.t){case"h":return bi(n.level,Y(n.c));case"p":return o`<p>${Y(n.c)}</p>`;case"ul":return o`<ul>
        ${n.items.map(r=>o`<li>${Y(r)}</li>`)}
      </ul>`;case"ol":return o`<ol>
        ${n.items.map(r=>o`<li>${Y(r)}</li>`)}
      </ol>`;case"code":return o`<pre><code>${n.v}</code></pre>`;case"quote":return o`<blockquote>${n.c.map(un)}</blockquote>`;case"hr":return o`<hr />`;case"table":return o`<div class="table-wrap">
        <table>
          <thead>
            <tr>
              ${n.head.map((r,e)=>o`<th class=${ln(n.align[e])} scope="col">${Y(r)}</th>`)}
            </tr>
          </thead>
          <tbody>
            ${n.rows.map(r=>o`<tr>
                  ${r.map((e,t)=>o`<td class=${ln(n.align[t])}>${Y(e)}</td>`)}
                </tr>`)}
          </tbody>
        </table>
      </div>`}}function ln(n){return n?`align-${n}`:""}function bi(n,r){switch(n){case 1:return o`<h1>${r}</h1>`;case 2:return o`<h2>${r}</h2>`;case 3:return o`<h3>${r}</h3>`;case 4:return o`<h4>${r}</h4>`;case 5:return o`<h5>${r}</h5>`;default:return o`<h6>${r}</h6>`}}var fe=k`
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
`;var at={attention:"needs attention",ok:"ok",neutral:""},ce=class extends y{constructor(){super(...arguments);this.values={};this.errors={}}static{this.styles=[_,k`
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
    `]}emit(e,t){this.dispatchEvent(new CustomEvent(e,{detail:t,bubbles:!0,composed:!0}))}setValue(e,t,s){this.values={...this.values,[e]:{...this.values[e],[t]:s}}}submit(e,t){e.preventDefault();let s=this.values[t.id]??{},i={};for(let d of t.fields){let l=s[d.name];d.kind==="bool"?i[d.name]=l===!0:i[d.name]=typeof l=="string"?l:""}let a=t.fields.find(d=>d.required&&d.kind!=="bool"&&!String(i[d.name]).trim());if(a){this.errors={...this.errors,[t.id]:`${a.label} is required.`};return}this.errors={...this.errors,[t.id]:""},this.emit("augment-form",{id:t.id,values:i})}block(e){switch(e.type){case"text":return o`<p class="augment-text">${e.text}</p>`;case"facts":return o`<dl class="facts">
          ${e.rows.map(t=>o`<dt>${t.label}</dt>
                <dd>
                  ${t.value}${t.tone&&at[t.tone]?o`<span class="tone ${t.tone}">${at[t.tone]}</span>`:c}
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
                ${t.tone&&at[t.tone]?o`<span class="tone ${t.tone}">${at[t.tone]}</span>`:c}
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
    `:c:c}};u([f({attribute:!1})],ce.prototype,"view",2),u([f({attribute:!1})],ce.prototype,"result",2),u([h()],ce.prototype,"values",2),u([h()],ce.prototype,"errors",2);customElements.define("escurel-augment",ce);var pn=[{id:"background",label:"Start in background"},{id:"plan",label:"First make a plan"},{id:"terminal",label:"Start in terminal"},{id:"skill",label:"View skill"}],X=class extends y{constructor(){super(...arguments);this.noun="skill";this.label="";this.title="";this.header="";this.items=[];this.open=!1;this.onDocClick=e=>{this.open&&!e.composedPath().includes(this)&&this.close()}}static{this.properties={noun:{type:String},label:{type:String},title:{type:String},header:{type:String},items:{attribute:!1},open:{state:!0}}}createRenderRoot(){return this}connectedCallback(){super.connectedCallback(),document.addEventListener("mousedown",this.onDocClick)}disconnectedCallback(){document.removeEventListener("mousedown",this.onDocClick),super.disconnectedCallback()}toggle(){this.open?this.close():this.openMenu()}openMenu(){this.open=!0,this.updateComplete.then(()=>{this.placeMenu(),this.renderRoot.querySelector('[role="menuitem"]')?.focus()})}placeMenu(){let e=this.renderRoot.querySelector('[role="menu"]');if(!e)return;e.classList.remove("up");let t=e.getBoundingClientRect(),s=this.renderRoot.querySelector(".split")?.getBoundingClientRect();t.bottom>window.innerHeight&&s&&s.top>=t.height+4&&e.classList.add("up")}close(){this.open&&(this.open=!1,this.renderRoot.querySelector(".chevron")?.focus(),this.dispatchEvent(new CustomEvent("escurel-menu-closed",{bubbles:!0,composed:!0})))}select(e){this.dispatchEvent(new CustomEvent("select",{detail:e,bubbles:!0,composed:!0})),this.close()}onChevronKey(e){e.key!=="ArrowDown"||this.open||(e.preventDefault(),this.openMenu())}onMenuKey(e){let t=Array.from(this.renderRoot.querySelectorAll('[role="menuitem"]')),s=t.indexOf(e.target),i=a=>{e.preventDefault(),t[(a+t.length)%t.length]?.focus()};switch(e.key){case"Escape":return e.preventDefault(),this.close();case"ArrowDown":return i(s+1);case"ArrowUp":return i(s-1);case"Home":return i(0);case"End":return i(t.length-1);case"Tab":return this.close()}}render(){return o`<span class="split">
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
    </span>`}};u([f()],X.prototype,"noun",2),u([f()],X.prototype,"label",2),u([f()],X.prototype,"title",2),u([f()],X.prototype,"header",2),u([f({attribute:!1})],X.prototype,"items",2),u([h()],X.prototype,"open",2);customElements.get("escurel-split-button")||customElements.define("escurel-split-button",X);var ve=class extends y{constructor(){super(...arguments);this.editable=!1;this.source=!1}static{this.properties={field:{attribute:!1},editable:{type:Boolean},source:{type:Boolean}}}createRenderRoot(){return this}emit(e,t="escurel-message"){this.dispatchEvent(new CustomEvent(t,{detail:e,bubbles:!0,composed:!0}))}instanceButton(e){let{skill:t,wikilink:s,id:i}=e;return o`<escurel-split-button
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
      >`;if(e.links?.length)return o`<span class="links">${e.links.map(t=>this.instanceButton(t))}</span>`;switch(e.render){case"badge":return o`<span class="badge">${e.display}</span>`;case"markdown":return o`<div class="markdown md">${V(e.display)}</div>`}switch(e.kind){case"bool":return this.editable?o`<input type="checkbox" aria-label=${e.label} .checked=${e.value===!0} />`:o`<span class="value">${e.value===!0?"Yes":"No"}</span>`;default:return o`<span class="value">${e.display}</span>`}}render(){let e=this.field;return o`<div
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
    </div>`}};u([f({attribute:!1})],ve.prototype,"field",2),u([f({type:Boolean})],ve.prototype,"editable",2),u([f({type:Boolean})],ve.prototype,"source",2);customElements.define("escurel-field",ve);var xi=n=>/^-?\d+([.,]\d+)?$/.test(n),yi=n=>!!n&&/^https?:\/\/\S+$/i.test(n),Lt=class extends y{static{this.properties={preview:{attribute:!1},resource:{}}}static{this.styles=[_,k`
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
    `]}openOriginal(){this.dispatchEvent(new CustomEvent("open-original",{bubbles:!0,composed:!0}))}head(r){return o`<header>
      <span class="badge" title="This data lives in the source system; edit it there"
        >${te()}read-only (source)</span
      >
      ${r?o`<span class="source">${r}</span>`:c}
      ${this.resource?yi(this.resource)?o`<a class="resource" href=${this.resource} rel="noopener noreferrer"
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
                          ${e.map(t=>o`<td class=${xi(t)?"num":""}>${t}</td>`)}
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
          <div role="alert" title=${r.code}>The source could not be read: ${r.message}</div>`}}};customElements.get("escurel-source-preview")||customElements.define("escurel-source-preview",Lt);var ki=[{id:"background",label:"Start in background"},{id:"plan",label:"First make a plan"},{id:"terminal",label:"Start in terminal"},{id:"skill",label:"View skill"}],wi=[{id:"plan",label:"Review experiment plan"},{id:"skill",label:"View skill"}],$i=[{id:"background",label:"Start in background"},{id:"skill",label:"View skill"}],_i=n=>n==="auto"?"Agent changes apply without review":n==="confirm"?"Agent asks you to confirm first":"Agent changes need your approval",Ri=n=>`Autonomy of this skill: ${n}. ${n==="auto"?"An agent may change this page directly.":"An agent proposes a change and you decide before anything is applied."}`,se=class extends y{constructor(){super(...arguments);this.hideViewToggle=!1;this.view="page"}static{this.styles=[_,We,mr,fe,k`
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
        gap: 6px;
        align-items: center;
        padding: 4px 8px;
        border-radius: 2px;
        border: 1px solid var(--vscode-editorWarning-foreground);
        color: color-mix(
          in srgb,
          var(--vscode-editorWarning-foreground) 55%,
          var(--vscode-foreground)
        );
      }
      .gate.auto {
        border-color: var(--escurel-run);
        color: var(--escurel-run);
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
    `]}static{this.properties={model:{attribute:!1},error:{attribute:!1},view:{state:!0}}}connectedCallback(){super.connectedCallback(),this.addEventListener("escurel-wikilink",e=>this.onWikilink(e))}onWikilink(e){this.send({type:"open-wikilink",wikilink:e.detail})}send(e){this.dispatchEvent(new CustomEvent("escurel-message",{detail:e,bubbles:!0,composed:!0}))}showRaw(){this.view="markdown",this.send({type:"show-raw"})}start(e,t){if(t==="skill")return this.send({type:"view-skill",skill:e});this.send({type:"start-skill",skill:e,mode:t})}reportSection(e){let t=e.views.filter(i=>i.kind==="kpi"),s=e.views.filter(i=>i.kind==="table");return o`<section class="report">
      <h2>${e.title}</h2>
      ${t.length?o`<div class="kpis">
              ${t.map(i=>o`<div class="kpi">
                    <div class="kpi-value">${i.value}</div>
                    <div class="kpi-label">${i.label}</div>
                  </div>`)}
            </div>`:c}
      ${s.map(i=>o`${i.constants?.length?o`<p class="muted constants">
                    Same on every row: ${i.constants.map(([a,d])=>`${a} ${d}`).join(" \xB7 ")}
                  </p>`:c}
            <table>
              <thead>
                <tr>
                  ${i.columns.map(a=>o`<th scope="col">${a}</th>`)}
                </tr>
              </thead>
              <tbody>
                ${i.rows.map(a=>o`<tr>
                      ${a.map((d,l)=>o`<td data-label=${i.columns[l]??""}>${d}</td>`)}
                    </tr>`)}
              </tbody>
            </table>

            ${i.more?o`<p class="muted more">${i.more} more not shown</p>`:c}`)}
      ${e.chartsNote?o`<p class="muted charts-note">The chart for this report is not drawn in this view.</p>`:c}
    </section>`}sourceStrip(e,t){let s=Gr(e);return o`<div class="source-strip ${s.problem?"problem":""}" role="note">
      <div class="head">
        <strong>${te()} ${s.headline}</strong>
        ${s.chips.map(i=>o`<span class="chip external" title=${i.title}>${te()} ${i.label}</span>`)}
        <span class="spacer"></span>
        ${s.notes.action?o`<button
                class="add-note"
                title="Open the Markdown tab, where your notes live"
                @click=${()=>this.showRaw()}
              >
                ${s.notes.action}
              </button>`:c}
        ${(e.writableColumns??[]).map(i=>o`<button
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
              ${s.issue.retry?o`<button class="retry" @click=${()=>this.send({type:"refresh"})}>
                      Retry
                    </button>`:c}
            </div>`:c}
      ${t?this.writeBackLine(t):c}
    </div>`}writeBackLine(e){let t=e.outcome==="failed"||e.outcome==="rejected"||e.outcome==="conflict",s=Yr(e.outcome),i=s.tone==="ok"?re():s.tone==="pending"?me():ge();return o`<div class="write-back ${t?"problem":""}" role="status">
      <span class="lead">${i}<span>${s.word}</span></span
      >${Qr(e)}
    </div>`}render(){if(this.error)return o`<div class="status error">${this.error}</div>`;let e=this.model;if(!e)return o`<div class="status">Loading…</div>`;let t=e.skill.autonomy;return o`
      <header>
        ${this.hideViewToggle?c:o`<span class="toggle" role="group" aria-label="View">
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
            </span>`}
        <span class="gate ${t}" title=${Ri(t)}
          >${t==="auto"?"\u25CF ":"\u26A0 "}${_i(t)}${e.skill.readOnly?o` · <span class="chip">${e.skill.layer} · read-only</span>`:c}</span
        >
      </header>
      <h1>${e.title}</h1>
      <div class="subline">
        ${e.lastWrittenBy?o`Last written by ${e.lastWrittenBy}`:c}
        <button
          class="runs-link show-runs"
          title="Open Runs, showing only the runs that worked on this record"
          @click=${()=>this.send({type:"show-runs"})}
        >
          Runs for this record
        </button>
        ${e.chat?o`<button
              class="runs-link ask-record"
              title="Open Chat about this record: it is the context of every question"
              @click=${()=>this.send({type:"ask-about-record"})}
            >
              Ask about this record
            </button>`:c}
      </div>
      <details class="page-meta">
        <summary>Page details</summary>
        <div>page id ${e.pageId} · data from ${Qe(e.skill.backend)}</div>
      </details>
      <div class="skill-row">
        skill
        <button
          class="skill-link"
          title="View skill"
          @click=${()=>this.send({type:"view-skill",skill:e.skill.id})}
        >
          ${e.skill.id}
        </button>
        ${(e.skill.summary??e.skill.description)?.trim()?` \u2014 ${(e.skill.summary??e.skill.description).trim()}`:c}
      </div>
      ${e.skill.facts?.length?o`<div class="skill-facts">
              ${e.skill.stale?o`<span class="stale-badge">Stale</span>`:c}
              ${e.skill.facts.filter(s=>s!=="stale").join(" \xB7 ")}
            </div>`:c}
      ${e.viewer?o`<div class="viewer">
              ${e.report?"Figures from":"Chart:"}
              <button
                class="open-report"
                @click=${()=>this.send({type:"view-skill",skill:e.viewer.report})}
              >
                ${e.viewer.report}
              </button>
              ${e.report?c:"(rendered by Peacock)"}
            </div>`:c}
      ${e.thread?o`<div class="thread-strip">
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
                      >${nt(e.thread.runStatus)}</span
                    >`:c}
              <span aria-hidden="true">→</span>
              <span>this page</span>
            </div>`:c}
      ${e.source&&!e.thread?o`<p class="muted no-thread-note">${Xr(!0,!1)}</p>`:c}
      ${e.source?this.sourceStrip(e.source,e.writeBack):e.writeBack?this.writeBackLine(e.writeBack):c}

      <section class="fields">
        ${e.fields.map(s=>o`<escurel-field .field=${s} ?editable=${e.editable} ?source=${Fr(e.source,s)}></escurel-field>`)}
        ${e.source?c:o`<p class="muted readonly-note">
                ${e.editable?"Editing a field updates your live draft.":"This form is read-only. Switch to Markdown to edit; a save is held as your draft until you promote it."}
              </p>`}
      </section>

      ${e.report?this.reportSection(e.report):c}
      ${e.augment?o`<escurel-augment
              .view=${e.augment}
              .result=${this.augmentResult}
              @augment-action=${s=>this.send({type:"augment-action",id:s.detail.id})}
              @augment-form=${s=>this.send({type:"augment-form",id:s.detail.id,values:s.detail.values})}
            ></escurel-augment>`:c}
      ${e.preview?o`<section>
              <h2>${te()}Source data · read-only</h2>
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

      <section>
        <h2>Body</h2>
        <div class="body md">
          ${V(e.body,e.charts?new Map(Object.entries(e.charts)):void 0)}
        </div>
      </section>

      ${e.actions.length?o`<section>
              <h2>Follow-ups <span class="muted">declared by skill ${e.skill.id}</span></h2>
              <div class="actions">
                ${e.actions.map(s=>o`<escurel-split-button
                      class="skill-button"
                      noun="skill"
                      .label=${s.label}
                      title=${s.skill==="evolve_run"?"Review the problem revision and make an experiment plan":`Starts skill ${s.skill} with an agent on this page`}
                      .header=${`skill ${s.skill}`}
                      .items=${s.skill==="evolve_run"?wi:Kr(s.skill)?$i:ki}
                      @primary=${()=>this.start(s.skill,s.skill==="evolve_run"?"plan":"background")}
                      @select=${i=>this.start(s.skill,i.detail)}
                    ></escurel-split-button>`)}
              </div>
            </section>`:c}
    `}};u([f({attribute:!1})],se.prototype,"model",2),u([f({attribute:!1})],se.prototype,"error",2),u([f({attribute:!1})],se.prototype,"augmentResult",2),u([f({type:Boolean})],se.prototype,"hideViewToggle",2),u([h()],se.prototype,"view",2);customElements.define("escurel-page-as-ui",se);var Ti=/^(\d{4}-\d\d-\d\d)[ T](\d\d:\d\d:\d\d)(?:\.(\d+))?(Z|[+-]\d\d:?\d\d)?$/;function q(n){if(typeof n!="string")return;let r=Ti.exec(n.trim());if(!r)return;let[,e,t,s,i]=r,a=(s??"").slice(0,3).padEnd(3,"0"),d=new Date(`${e}T${t}.${a}${i??"Z"}`);return Number.isNaN(d.getTime())?void 0:d}var Ft=n=>String(n).padStart(2,"0");function Ot(n){let r=q(n);return r?`${Ft(r.getUTCHours())}:${Ft(r.getUTCMinutes())}:${Ft(r.getUTCSeconds())}`:""}function be(n){let r=q(n);return r?`${r.toISOString().slice(0,10)} ${Ot(n)} UTC`:""}function hn(n,r){let e=q(n),t=q(r);return!e||!t?"":Bt(t.getTime()-e.getTime())}function Bt(n,r={}){let e=Math.max(0,Math.round(n));if(e<1e3)return`${e} ms`;if(r.tenths&&e<1e4&&e%1e3!==0)return`${(e/1e3).toFixed(1).replace(/\.0$/,"")} s`;let t=Math.round(e/1e3);if(t<60)return`${t} s`;let s=t%60;return s?`${Math.floor(t/60)} min ${s} s`:`${Math.floor(t/60)} min`}function dt(n,r=new Date){let e=q(n);if(!e)return"";let t=Math.max(0,Math.floor((r.getTime()-e.getTime())/6e4));if(t<1)return"just now";if(t<60)return`${t} min ago`;let s=Math.floor(t/60);return s<24?`${s} h ago`:`${Math.floor(s/24)} d ago`}var Le=class extends y{static{this.properties={model:{attribute:!1},error:{type:String}}}static{this.styles=[_,k`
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
      .status.error {
        color: var(--vscode-errorForeground);
      }
    `]}send(r){this.dispatchEvent(new CustomEvent("escurel-message",{detail:r,bubbles:!0,composed:!0}))}render(){if(this.error)return o`<div class="status error">${this.error}</div>`;let r=this.model;if(!r)return o`<div class="status">Loading…</div>`;let e=[r.fields.length?"":"no fields declared",r.instances.items.length?"":"no records yet",r.runs.length?"":"no runs yet"].filter(Boolean);return o`
      <span class="kind">Skill</span>
      <div class="title-row">
        <h1>${r.title}</h1>
        <button
          class="show-markdown"
          title="Open the skill's Markdown source"
          @click=${()=>this.send({type:"show-raw"})}
        >
          Show Markdown
        </button>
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

      <section class="about">
        <h2>
          About ${r.readOnly?o`<span class="chip">${te()} read-only</span>`:c}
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
      ${r.actions.length||r.declaredActions?.length?o`<section class="follow-ups">
              <h2>
                What it can start <span class="muted">actions declared by this skill</span>
              </h2>
              ${r.actions.length?o`<div class="actions">
                    ${r.actions.map((t,s)=>o`<button
                          class=${s===0?"primary":""}
                          title=${`Starts skill ${t.skill}; you pick the record it works on`}
                          @click=${()=>this.send({type:"start-skill",skill:t.skill,mode:"run"})}
                        >
                          ${t.label} → ${t.skill}
                        </button>`)}
                  </div>`:c}
              ${(()=>{let t=(r.declaredActions??[]).filter(s=>!r.actions.some(i=>i.label===s.label&&i.skill===s.event));return t.length?o`<ul class="rows">
                  ${t.map(s=>o`<li>
                        <span class="chip">${s.kind}</span>
                        <strong>${s.label}</strong>
                        <span class="muted">${s.event?`\u2192 ${s.event}`:s.prompt??s.name}</span>
                      </li>`)}
                </ul>`:c})()}
            </section>`:c}
      ${r.instances.items.length?o`<section class="instances">
              <h2>
                Records
                <span class="muted"
                  >first
                  ${r.instances.items.length}${r.instances.more?", more in Knowledge":""}</span
                >
              </h2>
              <ul class="rows">
                ${r.instances.items.map(t=>o`<li>
                      <button
                        class="link"
                        @click=${()=>this.send({type:"open-page",pageId:t.pageId})}
                      >
                        ${t.title}
                      </button>
                    </li>`)}
              </ul>
            </section>`:c}
      ${r.runs.length?o`<section class="runs">
              <h2>Recent runs <span class="muted">latest events for this skill</span></h2>
              <ul class="rows">
                ${r.runs.map(t=>o`<li>
                      <span class="state ${t.state}">${t.state}</span>
                      <button
                        class="link"
                        @click=${()=>this.send({type:"open-thread",rootEventId:t.rootEventId})}
                      >
                        ${t.title}
                      </button>
                      ${t.runId?o`<button
                              class="link open-run"
                              @click=${()=>this.send({type:"open-run",runId:t.runId})}
                            >
                              Open run
                            </button>`:c}
                      <span class="muted">${dt(t.at)}</span>
                    </li>`)}
              </ul>
            </section>`:c}
      ${e.length?o`<p class="muted nothing-yet">${Si(e)}.</p>`:c}
    `}};u([f({attribute:!1})],Le.prototype,"model",2),u([f()],Le.prototype,"error",2);function Si(n){let r=n.length>1?`${n.slice(0,-1).join(", ")} and ${n.at(-1)}`:n[0]??"";return r.charAt(0).toUpperCase()+r.slice(1)}customElements.define("escurel-skill-page",Le);function gn(n,r){let e=Array.from(n);if(e.length<=r)return n;if(r<=0)return"";if(r===1)return"\u2026";let t=r-1,s=Math.ceil(t/2),i=t-s;return`${e.slice(0,s).join("")}\u2026${i>0?e.slice(-i).join(""):""}`}var lt=k`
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
`;function ct(n,r,e){return o`<div class="confirm" role="alertdialog" aria-label=${n.message}>
    <strong>${n.message}</strong>
    <button class="danger confirm-yes" @click=${r}>${n.button}</button>
    <button class="confirm-no" @click=${e}>Keep it</button>
    <span class="detail">${n.detail}</span>
  </div>`}function ie(n){switch(n){case"cancel":return{message:"Cancel this run?",detail:"Work already done is kept. The run stops and shows as cancelled.",button:"Cancel run"};case"pause":return{message:"Pause agents for the whole tenant?",detail:"New work waits until an admin resumes them. Runs in progress finish.",button:"Pause agents"};default:return}}var Dt=class extends y{static{this.properties={detail:{attribute:!1},nodeId:{type:String},confirming:{state:!0}}}static{this.styles=[_,We,lt,k`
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
    `]}send(r){this.dispatchEvent(new CustomEvent("escurel-message",{detail:r,bubbles:!0,composed:!0}))}onStartSkill(r,e,t){this.send({type:"start-skill",skill:r,pageId:e,mode:t})}onSelectSkill(r,e,t){t==="skill"?this.send({type:"view-skill",skill:r}):this.send({type:"start-skill",skill:r,pageId:e,mode:t})}onRunControl(r){if(ie(r)&&this.confirming!==r){this.confirming=r;return}this.confirming=void 0;let e=this.nodeId??this.detail?.actions?.runId;this.send({type:"run-control",action:r,runId:e})}renderSkillActions(r){return o`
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
        ${this.confirming&&ie(this.confirming)?ct(ie(this.confirming),()=>this.onRunControl(this.confirming),()=>this.confirming=void 0):c}
      </div>
    `}renderActions(r){if(!r)return c;let e=!!r.skills?.actions?.length,t=!!r.controls?.length;return!e&&!t?c:o`
      <div class="actions-wrapper">
        ${e?this.renderSkillActions(r.skills):c}
        ${t?this.renderControlActions(r.controls):c}
      </div>
    `}copy(r,e){navigator.clipboard?.writeText(e).catch(()=>{}),this.dispatchEvent(new CustomEvent("escurel-copied",{detail:r,bubbles:!0,composed:!0}))}renderValue(r){return r.tech&&r.v.length>24?o`<span class="id" title=${r.v}>${gn(r.v,24)}</span
      ><button
        type="button"
        class="copy"
        aria-label=${`Copy ${r.k}`}
        @click=${()=>this.copy(r.k,r.v)}
      >
        Copy
      </button>`:o`${r.v}`}renderRows(r){return o`<dl>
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
              >${V(r.body)}</div>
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
    `}};customElements.get("escurel-thread-inspector")||customElements.define("escurel-thread-inspector",Dt);var zt=class extends y{constructor(){super(...arguments);this.onKeydown=e=>{e.key!=="Escape"||e.defaultPrevented||!this.shown||this.emit({type:"focus-canvas",rootEventId:this.shown.rootEventId})}}static{this.properties={shown:{attribute:!1}}}static{this.styles=[_,k`
      :host {
        display: block;
        height: 100%;
        overflow: auto;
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
    `]}connectedCallback(){super.connectedCallback(),this.addEventListener("keydown",this.onKeydown)}disconnectedCallback(){this.removeEventListener("keydown",this.onKeydown),super.disconnectedCallback()}emit(e){this.dispatchEvent(new CustomEvent("escurel-message",{detail:e,bubbles:!0,composed:!0}))}onInspectorMessage(e){e.stopPropagation();let t=this.shown,s=e.detail;t&&(s.type!=="start-skill"&&s.type!=="view-skill"&&s.type!=="run-control"&&s.type!=="open-link"&&s.type!=="open-wikilink"||this.emit({type:"details-action",rootEventId:t.rootEventId,message:s}))}render(){let e=this.shown,t=o`<button
      class="explain"
      aria-label="Explain this view"
      title="Explain this view"
      @click=${()=>this.emit({type:"explain-view"})}
    >Explain this view</button>`;return e?o`${t}<escurel-thread-inspector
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
      </div>`}};customElements.get("escurel-details")||customElements.define("escurel-details",zt);var ut=class extends y{static{this.styles=[_,k`
      :host {
        padding: 12px 20px 40px;
      }
      .status {
        color: var(--escurel-muted);
      }
    `]}send(r){this.dispatchEvent(new CustomEvent("escurel-message",{detail:r,bubbles:!0,composed:!0}))}render(){return this.view?o`<escurel-augment
      .view=${{...this.view,forms:[],actions:[]}}
      @augment-action=${r=>this.send({type:"augment-action",id:r.detail.id})}
    ></escurel-augment>`:o`<div class="status">Loading…</div>`}};u([f({attribute:!1})],ut.prototype,"view",2);customElements.define("escurel-review-preview",ut);var A=class extends y{constructor(){super(...arguments);this.open=!1;this.skill="";this.pageId="";this.mode="run";this.skills=[];this.selectedSkill="";this.selectedPageId="";this.selectedHarness="";this.selectedMode="run";this.titleInput="";this.bodyInput="";this.loadingRuntimes=!1;this.submitting=!1;this.errorMessage=""}static{this.styles=[_,k`
      :host {
        display: none;
      }
      :host([open]) {
        display: block;
        position: fixed;
        inset: 0;
        z-index: 1000;
      }
      .backdrop {
        position: fixed;
        inset: 0;
        background: color-mix(in srgb, var(--vscode-foreground, #0f172a) 32%, transparent);
        display: flex;
        align-items: center;
        justify-content: center;
        padding: 16px;
        box-sizing: border-box;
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
    `]}get effectiveRuntimes(){return this.loadedRuntimes??this.runtimes??[]}willUpdate(e){e.has("open")&&this.open&&(this.selectedSkill=this.skill,this.selectedPageId=this.pageId,this.selectedMode=this.mode,this.errorMessage="",this.confirmation=void 0,this.titleInput="",this.bodyInput="",this.loadedRuntimes=void 0,this.syncDefaultHarness(),this.transport?.listRuntimes&&this.refreshRuntimes()),e.has("skill")&&this.open&&(this.selectedSkill=this.skill),e.has("pageId")&&this.open&&(this.selectedPageId=this.pageId),e.has("mode")&&this.open&&(this.selectedMode=this.mode),e.has("runtimes")&&this.open&&this.syncDefaultHarness()}syncDefaultHarness(){let e=G(this.effectiveRuntimes);this.selectedHarness&&e.harnesses.some(t=>t.name===this.selectedHarness)||(this.selectedHarness=e.harnesses[0]?.name??"")}async refreshRuntimes(){if(this.transport?.listRuntimes){this.loadingRuntimes=!0;try{let e=await this.transport.listRuntimes();this.loadedRuntimes=e.runtimes??[],this.syncDefaultHarness()}catch{this.loadedRuntimes=this.runtimes??[]}finally{this.loadingRuntimes=!1}}}close(){this.open=!1,this.dispatchEvent(new CustomEvent("escurel-close",{bubbles:!0,composed:!0}))}onKeyDown(e){e.key==="Escape"&&(e.preventDefault(),this.close())}emitStartRunner(){this.dispatchEvent(new CustomEvent("escurel-start-runner",{bubbles:!0,composed:!0}))}emitJumpToRun(){this.confirmation&&(this.dispatchEvent(new CustomEvent("escurel-open-run",{detail:{eventId:this.confirmation.eventId,...this.confirmation.runId?{runId:this.confirmation.runId}:{},skill:this.confirmation.skill,...this.confirmation.pageId?{pageId:this.confirmation.pageId}:{}},bubbles:!0,composed:!0})),this.close())}async submit(){if(!this.transport?.captureEvent){this.errorMessage="This transport does not support capturing trigger events.";return}let e=this.selectedSkill.trim();if(!e){this.errorMessage="Choose a skill to run.";return}this.submitting=!0,this.errorMessage="";try{let t=Ve({skill:e,...this.selectedPageId.trim()?{pageId:this.selectedPageId.trim()}:{},mode:this.selectedMode,...this.selectedHarness.trim()?{harness:this.selectedHarness.trim()}:{},...this.titleInput.trim()?{title:this.titleInput.trim()}:{},...this.bodyInput.trim()?{body:this.bodyInput.trim()}:{}}),s=await this.transport.captureEvent(t);this.confirmation={eventId:s.event_id,...s.run_id?{runId:s.run_id}:{},skill:e,pageId:this.selectedPageId.trim()},this.dispatchEvent(new CustomEvent("escurel-triggered",{detail:{eventId:s.event_id,...s.run_id?{runId:s.run_id}:{},skill:e,mode:this.selectedMode,harness:this.selectedHarness||void 0},bubbles:!0,composed:!0}))}catch(t){this.errorMessage=t instanceof Error?t.message:String(t)}finally{this.submitting=!1}}render(){if(!this.open)return c;let e=G(this.effectiveRuntimes),t=e.onlineCount>0;return o`
      <div
        class="backdrop"
        @click=${s=>{s.target===s.currentTarget&&this.close()}}
        @keydown=${this.onKeyDown}
      >
        <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="trigger-title">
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
            <label for="trigger-page">Target page (optional)</label>
            <input
              id="trigger-page"
              name="pageId"
              type="text"
              placeholder="instances/vendor/nordic-freight"
              .value=${this.selectedPageId}
              @input=${s=>{this.selectedPageId=s.target.value}}
            />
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
        </div>
      </div>
    `}};u([f({type:Boolean,reflect:!0})],A.prototype,"open",2),u([f({attribute:!1})],A.prototype,"transport",2),u([f({type:String})],A.prototype,"skill",2),u([f({type:String})],A.prototype,"pageId",2),u([f({type:String})],A.prototype,"mode",2),u([f({attribute:!1})],A.prototype,"skills",2),u([f({attribute:!1})],A.prototype,"runtimes",2),u([h()],A.prototype,"loadedRuntimes",2),u([h()],A.prototype,"selectedSkill",2),u([h()],A.prototype,"selectedPageId",2),u([h()],A.prototype,"selectedHarness",2),u([h()],A.prototype,"selectedMode",2),u([h()],A.prototype,"titleInput",2),u([h()],A.prototype,"bodyInput",2),u([h()],A.prototype,"loadingRuntimes",2),u([h()],A.prototype,"submitting",2),u([h()],A.prototype,"errorMessage",2),u([h()],A.prototype,"confirmation",2);customElements.get("escurel-trigger-dialog")||customElements.define("escurel-trigger-dialog",A);var R=class extends y{constructor(){super(...arguments);this.skills=[];this.instancesBySkill={};this.expandedSkills={};this.drafts=[];this.canListDrafts=!1;this.searchQuery="";this.searchHits=[];this.searching=!1;this.activeView={kind:"home"};this.contextOpen=!1;this.rawMode=!1;this.rawContent="";this.saving=!1;this.statusMessage="";this.errorMessage="";this.loaded=!1;this.runtimes=[];this.triggerOpen=!1;this.triggerSkill="";this.triggerPageId="";this.triggerMode="run"}static{this.properties={transport:{attribute:!1},initialPageId:{type:String},initialSkillId:{type:String},initialDraftId:{type:String}}}get activePageId(){return this.activeView.kind==="page"?this.activeView.pageId:void 0}static{this.styles=[_,k`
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
        grid-template-columns: 260px minmax(0, 1fr) 280px;
        height: 100%;
        min-height: 480px;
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
      .pane-context {
        border-left: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #F8FAFC);
        padding: 12px;
        overflow: auto;
        min-width: 0;
        overflow-wrap: anywhere;
        display: flex;
        flex-direction: column;
        gap: 14px;
      }
      .context-drawer-head {
        display: none;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
      }
      .context-toggle {
        display: none;
        white-space: nowrap;
        flex-shrink: 0;
      }
      @container (max-width: 860px) {
        .shell {
          grid-template-columns: 220px minmax(0, 1fr);
        }
        .pane-context {
          display: none;
        }
        .context-toggle {
          display: inline-flex;
          align-items: center;
        }
        .shell.context-open .pane-context {
          display: flex;
          position: absolute;
          top: 0;
          right: 0;
          bottom: 0;
          width: min(320px, 85%);
          z-index: 20;
          box-shadow: -8px 0 24px rgba(15, 23, 42, 0.14);
        }
        .shell.context-open .context-drawer-head {
          display: flex;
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
        gap: 8px;
        padding: 8px 16px;
        border-bottom: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #F8FAFC);
      }
      .doc-path {
        min-width: 0;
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
      .draft-structured-diff {
        padding: 0 20px 12px;
        display: flex;
        flex-direction: column;
        gap: 8px;
      }
      .diff-badge {
        font-size: 0.82em;
        font-weight: 600;
        padding: 4px 8px;
        border-radius: 4px;
        border: 1px solid var(--escurel-border);
      }
      .diff-badge.new {
        color: var(--vscode-charts-green, #15803D);
        border-color: var(--vscode-charts-green, #15803D);
      }
      .diff-badge.warn {
        color: var(--vscode-editorWarning-foreground, #B45309);
        border-color: var(--vscode-editorWarning-foreground, #B45309);
      }
      .diff-fm-list {
        list-style: none;
        margin: 0;
        padding: 0;
        display: flex;
        flex-direction: column;
        gap: 4px;
      }
      .diff-fm-row {
        padding: 4px 8px;
        border: 1px solid var(--escurel-border);
        border-radius: 4px;
        font-family: var(--vscode-editor-font-family, ui-monospace, SFMono-Regular, monospace);
        font-size: 0.88em;
        overflow-wrap: anywhere;
      }
      .diff-fm-row.added {
        color: var(--vscode-charts-green, #15803D);
      }
      .diff-fm-row.removed {
        color: var(--vscode-errorForeground, #B91C1C);
      }
      .diff-fm-row.changed {
        color: var(--vscode-editorWarning-foreground, #B45309);
      }
      .diff-block-card {
        border: 1px solid var(--escurel-border);
        border-radius: 4px;
        padding: 8px 10px;
        background: var(--vscode-textCodeBlock-background, #F8FAFC);
      }
      .diff-block-head {
        font-size: 0.78em;
        font-weight: 600;
        text-transform: uppercase;
        color: var(--escurel-muted);
        margin-bottom: 4px;
      }
      .diff-block-body {
        white-space: pre-wrap;
        overflow-wrap: anywhere;
        font-size: 0.9em;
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
    `]}updated(e){e.has("transport")&&this.transport&&this.transport!==this.lastTransport&&(this.lastTransport=this.transport,this.bootstrap())}async bootstrap(e={}){let t=this.transport;if(t){this.errorMessage="";try{let[s,i,a]=await Promise.all([t.listTools().catch(()=>[]),t.listSkills(),t.listRuntimes?t.listRuntimes().catch(()=>({runtimes:[]})):Promise.resolve({runtimes:[]})]);this.skills=i,this.runtimes=a.runtimes??[],this.canListDrafts=s.includes("list_drafts");let d=await Promise.all(i.map(async l=>{try{let p=await t.listInstances(l.id);return[l.id,p.instances]}catch{return[l.id,[]]}}));this.instancesBySkill=Object.fromEntries(d),this.canListDrafts?this.drafts=await t.listDrafts().catch(()=>[]):this.drafts=[],this.loaded=!0,e.preserveView||(this.initialPageId?await this.openPage(this.initialPageId):this.initialSkillId?this.openSkill(this.initialSkillId):this.initialDraftId&&await this.openDraft(this.initialDraftId))}catch(s){this.errorMessage=s instanceof Error?s.message:String(s)}}}get userSkills(){return this.skills.filter(e=>!et(e.id))}get systemSkills(){return this.skills.filter(e=>et(e.id))}resolvePageTitle(e,t){if(t&&t.trim()&&t.trim()!==e)return t.trim();for(let i of Object.values(this.instancesBySkill)){let a=i.find(d=>d.page_id===e);if(a){let d=a.frontmatter?.title??a.frontmatter?.name;if(typeof d=="string"&&d.trim())return d.trim()}}return(e.split("/").pop()??e).replace(/\.md$/i,"")}async onSearchInput(e){let t=e.target.value;this.searchQuery=t;let s=t.trim();if(!s||!this.transport){this.searchHits=[];return}this.searching=!0;try{let i=await this.transport.search(s);this.searchHits=i.hits}catch(i){this.errorMessage=i instanceof Error?i.message:String(i)}finally{this.searching=!1}}async openPage(e){let t=this.transport;if(t){this.errorMessage="",this.statusMessage="",this.activeView={kind:"page",pageId:e},this.rawMode=!1;try{let[s,i]=await Promise.all([t.expand(e,!0,!0),t.neighbours(e,"both").catch(()=>({page_id:e,inbound:[],outbound:[]}))]);this.activePage=s,this.neighbours=i;let a=s.page?.skill??e.split("/")[1]??"",d=this.skills.find(l=>l.id===a)??mn(a);this.activePageModel=It(s,d),this.rawContent=s.content??s.body??""}catch(s){this.errorMessage=s instanceof Error?s.message:String(s)}}}openSkill(e){this.errorMessage="",this.statusMessage="",this.activeView={kind:"skill",skillId:e},this.rawMode=!1,this.activePage=void 0,this.activePageModel=void 0,this.neighbours=void 0}async openDraft(e){let t=this.transport;if(t){this.errorMessage="",this.statusMessage="",this.activeView={kind:"draft",draftId:e},this.activeDraftDiff=void 0;try{let[s,i]=await Promise.all([t.getDraft(e),t.diffDraft?t.diffDraft(e).catch(()=>{}):Promise.resolve(void 0)]);this.activeDraft=s,this.activeDraftDiff=i,this.neighbours=void 0}catch(s){this.errorMessage=s instanceof Error?s.message:String(s)}}}async openWikilink(e){let t=this.transport;if(t)try{let s=await t.resolve(e);s.exists&&s.page?.page_id?await this.openPage(s.page.page_id):this.errorMessage=`Unresolved wikilink: ${e}`}catch(s){this.errorMessage=s instanceof Error?s.message:String(s)}}async saveRaw(){let e=this.transport,t=this.activePage;if(!(!e||!t?.page?.page_id)){this.saving=!0,this.errorMessage="",this.statusMessage="";try{let s=this.skills.find(a=>a.id===t.page?.skill),i=await e.updatePage(t.page.page_id,this.rawContent,t.content_sha256??"",s?.autonomy);if(i.held_for_review)this.statusMessage="Change held for review as a pending draft.";else{let a=await e.expand(t.page.page_id,!0,!0);this.activePage=a;let d=a.page?.skill??t.page.skill,l=this.skills.find(p=>p.id===d)??mn(d);this.activePageModel=It(a,l),this.rawContent=a.content??a.body??"",this.statusMessage=`Saved${i.new_version?` (${i.new_version})`:""}.`}}catch(s){this.errorMessage=s instanceof Error?s.message:String(s)}finally{this.saving=!1}}}async approveDraft(e){if(this.transport)try{await this.transport.promoteDraft(e),this.drafts=this.drafts.filter(t=>t.draft_id!==e),this.statusMessage=`Draft ${e} approved.`,this.activeDraft=void 0,this.activeDraftDiff=void 0,this.activeView={kind:"home"},await this.bootstrap({preserveView:!0})}catch(t){this.errorMessage=t instanceof Error?t.message:String(t)}}async discardDraft(e){if(this.transport)try{await this.transport.discardDraft(e),this.drafts=this.drafts.filter(t=>t.draft_id!==e),this.statusMessage=`Draft ${e} discarded.`,this.activeDraft=void 0,this.activeDraftDiff=void 0,this.activeView={kind:"home"},await this.bootstrap({preserveView:!0})}catch(t){this.errorMessage=t instanceof Error?t.message:String(t)}}toggleSkillExpanded(e){this.expandedSkills={...this.expandedSkills,[e]:!this.expandedSkills[e]}}buildOverview(){let e=this.userSkills,t=[{id:"open",title:"Skills",tone:"neutral",headline:`${e.length} skill${e.length===1?"":"s"}`,empty:"No skills loaded yet.",items:e.slice(0,6).map(s=>({key:`skill:${s.id}`,label:s.title??s.id,detail:s.summary??s.description,tone:"neutral"}))}];return this.canListDrafts&&t.push({id:"decisions",title:"Pending Drafts",tone:this.drafts.length?"attention":"ok",headline:this.drafts.length?`${this.drafts.length} waiting for review`:"All caught up",empty:"No drafts waiting for review.",items:this.drafts.map(s=>({key:`draft:${s.draft_id}`,label:this.resolvePageTitle(s.target_page_id),detail:s.reason??s.target_page_id,tone:"attention"}))}),{updatedAt:new Date().toISOString(),focusOn:!1,tiles:t}}buildContextDetails(){let e=this.activePage;if(!e?.page)return;let t=Object.entries(e.frontmatter??{}).slice(0,8).map(([s,i])=>({k:s,v:String(i??"")}));return{rootEventId:"explorer",nodeId:e.page.page_id,detail:{kindLabel:e.page.page_kind,title:typeof e.frontmatter.title=="string"?e.frontmatter.title:e.page.slug??e.page.page_id,rows:[...t,...e.page.last_written_by?[{k:"Last written by",v:e.page.last_written_by}]:[]],sideTitle:"Skill",side:[{k:"Skill",v:e.page.skill}]}}}openTrigger(e,t="",s="run"){this.triggerSkill=e,this.triggerPageId=t,this.triggerMode=s,this.triggerOpen=!0}onPageMessage(e){let t=e.detail;if(t.type==="show-raw")this.rawMode=!0;else if(t.type==="open-wikilink")this.openWikilink(t.wikilink);else if(t.type==="open-page"||t.pageId){let s=t.pageId;s&&this.openPage(s)}else if(t.type==="view-skill"){let s=this.activePage?.page?.skill;s&&this.openSkill(s)}else if(t.type==="start-skill"){let s=t.mode==="plan"?"plan":"run",i=this.activePage?.page?.page_id??"";this.openTrigger(t.skill,i,s)}}onOverviewMessage(e){let t=e.detail;t.type==="refresh"?this.bootstrap():t.type==="open"&&t.key&&(t.key.startsWith("skill:")?this.openSkill(t.key.slice(6)):t.key.startsWith("draft:")?this.openDraft(t.key.slice(6)):t.key.startsWith("page:")&&this.openPage(t.key.slice(5)))}renderSkillItem(e){let t=this.instancesBySkill[e.id]??[],s=!!this.expandedSkills[e.id],i=this.activeView.kind==="skill"&&this.activeView.skillId===e.id;return o`
      <li class="skill-group">
        <button
          class=${`skill-row ${i?"active":""}`}
          @click=${()=>{this.toggleSkillExpanded(e.id),this.openSkill(e.id)}}
        >
          <span>${s?"\u25BE":"\u25B8"} ${e.title??e.id}</span>
          <span class="count-badge">${t.length}</span>
        </button>
        ${s?o`
              <ul class="list instance-list">
                ${t.map(a=>{let d=this.activeView.kind==="page"&&this.activeView.pageId===a.page_id,l=typeof a.frontmatter.title=="string"?a.frontmatter.title:a.page_id.split("/").pop()??a.page_id;return o`
                    <li>
                      <button
                        class=${`instance-row ${d?"active":""}`}
                        @click=${()=>void this.openPage(a.page_id)}
                      >
                        <span>${l}</span>
                      </button>
                    </li>
                  `})}
              </ul>
            `:c}
      </li>
    `}renderCatalogue(){let e=this.userSkills,t=this.systemSkills,s=this.activeView.kind==="skill"&&et(this.activeView.skillId);return o`
      <aside class="pane-catalogue" aria-label="Knowledge catalogue">
        <div class="brand-row">
          <button
            class="home-btn"
            @click=${()=>{this.activeView={kind:"home"},this.rawMode=!1}}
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
                ${this.searchHits.length?this.searchHits.map(i=>o`
                        <button
                          class="search-hit"
                          @click=${()=>void this.openPage(i.page_id)}
                        >
                          <span class="hit-title">${i.slug??i.page_id}</span>
                          <span class="hit-snippet">${i.snippet}</span>
                        </button>
                      `):o`<p class="muted">No matching pages.</p>`}
              </section>
            `:c}

        <section>
          <div class="section-heading"><span>Skills</span></div>
          <ul class="list">
            ${e.map(i=>this.renderSkillItem(i))}
          </ul>
          ${t.length?o`
                <details class="system-skills" ?open=${s}>
                  <summary>System skills (${t.length})</summary>
                  <ul class="list">
                    ${t.map(i=>this.renderSkillItem(i))}
                  </ul>
                </details>
              `:c}
        </section>

        ${this.canListDrafts?o`
              <section class="drafts-section">
                <div class="section-heading">
                  <span>Pending Drafts</span>
                  <span class="count-badge">${this.drafts.length}</span>
                </div>
                ${this.drafts.length?o`
                      <ul class="list">
                        ${this.drafts.map(i=>{let a=this.activeView.kind==="draft"&&this.activeView.draftId===i.draft_id;return o`
                            <li>
                              <button
                                class=${`draft-item ${a?"active":""}`}
                                title=${i.target_page_id}
                                @click=${()=>void this.openDraft(i.draft_id)}
                              >
                                <span class="item-stack">
                                  <span class="item-title">${this.resolvePageTitle(i.target_page_id)}</span>
                                  <span class="item-sub">${i.target_page_id}</span>
                                </span>
                              </button>
                            </li>
                          `})}
                      </ul>
                    `:o`<p class="muted">No pending drafts.</p>`}
              </section>
            `:c}
      </aside>
    `}renderDocument(){let e=this.activeView,t=o`
      ${this.errorMessage?o`<div class="banner error" role="alert">${this.errorMessage}</div>`:c}
      ${this.statusMessage?o`<div class="banner" role="status">${this.statusMessage}</div>`:c}
    `;if(e.kind==="home")return o`
        <main class="pane-document">
          ${t}
          <escurel-overview
            .view=${this.loaded?this.buildOverview():void 0}
            @escurel-message=${this.onOverviewMessage}
          ></escurel-overview>
        </main>
      `;if(e.kind==="skill"){let s=this.skills.find(a=>a.id===e.skillId),i=s?jr(s,this.instancesBySkill[s.id]??[],[]):void 0;return o`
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
                Context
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
          ${t}
          <escurel-skill-page
            .model=${i}
            @escurel-message=${a=>{a.detail.type==="open-page"&&a.detail.pageId?this.openPage(a.detail.pageId):a.detail.type==="start-skill"&&a.detail.skill&&this.openTrigger(a.detail.skill,"",a.detail.mode==="plan"?"plan":"run")}}
          ></escurel-skill-page>
        </main>
      `}if(e.kind==="draft"){let s=this.activeDraft,i=this.activeDraftDiff?Br(this.activeDraftDiff):void 0;return o`
        <main class="pane-document">
          ${t}
          ${s?o`
                <div class="draft-header">
                  <div>
                    <strong>Draft: ${this.resolvePageTitle(s.target_page_id)}</strong>
                    <div class="muted">
                      ${s.target_page_id} · ${s.author}${s.reason?` \xB7 ${s.reason}`:""}
                    </div>
                  </div>
                  <div class="toolbar-actions">
                    <button
                      type="button"
                      class="context-toggle"
                      data-action="toggle-context"
                      aria-expanded=${this.contextOpen?"true":"false"}
                      @click=${()=>{this.contextOpen=!this.contextOpen}}
                    >
                      Context
                    </button>
                    <button
                      class="primary draft-approve"
                      @click=${()=>void this.approveDraft(s.draft_id)}
                    >
                      Approve
                    </button>
                    <button
                      class="draft-discard"
                      @click=${()=>void this.discardDraft(s.draft_id)}
                    >
                      Discard
                    </button>
                  </div>
                </div>
                <escurel-review-preview
                  .view=${{sections:[{id:"draft-summary",title:"Review summary",blocks:[{type:"facts",rows:[{label:"Target",value:s.target_page_id},{label:"Author",value:s.author},{label:"Status",value:s.status},...s.reason?[{label:"Reason",value:s.reason}]:[],...s.base_sha256?[{label:"Base SHA",value:s.base_sha256.slice(0,16)}]:[]]}]}],actions:[],forms:[]}}
                ></escurel-review-preview>
                ${i?o`
                      <div class="draft-structured-diff">
                        ${i.isNewPage?o`<div class="diff-badge new">New page (will be created on approve)</div>`:c}
                        ${i.baseMoved?o`<div class="diff-badge warn">Target changed since draft — promotion may need a merge.</div>`:c}
                        ${i.frontmatterChanges.length?o`
                              <div class="section-heading"><span>Frontmatter changes</span></div>
                              <ul class="diff-fm-list">
                                ${i.frontmatterChanges.map(a=>o`
                                    <li class=${`diff-fm-row ${a.kind}`}>
                                      ${a.kind==="added"?`+ ${a.key}: ${a.toText??""}`:a.kind==="removed"?`\u2212 ${a.key}: ${a.fromText??""}`:`~ ${a.key}: ${a.fromText??""} \u2192 ${a.toText??""}`}
                                    </li>
                                  `)}
                              </ul>
                            `:c}
                        ${i.blockChanges.length?o`
                              <div class="section-heading"><span>Body changes</span></div>
                              ${i.blockChanges.map(a=>o`
                                  <div class="diff-block-card">
                                    <div class="diff-block-head">${a.kind} · ${a.anchor}</div>
                                    <div class="diff-block-body">${a.preview}</div>
                                  </div>
                                `)}
                            `:c}
                      </div>
                    `:c}
                <div class="draft-diff">
                  <details class="raw-draft-details" ?open=${!i||!i.hasChanges}>
                    <summary>Raw proposed Markdown</summary>
                    <pre>${s.content}</pre>
                  </details>
                </div>
              `:o`<p class="muted loading-note">Loading draft…</p>`}
        </main>
      `}return o`
      <main class="pane-document">
        <div class="doc-toolbar">
          <span class="muted doc-path" title=${e.pageId}>${e.pageId}</span>
          <div class="toolbar-actions">
            <button
              type="button"
              class="context-toggle"
              data-action="toggle-context"
              aria-expanded=${this.contextOpen?"true":"false"}
              @click=${()=>{this.contextOpen=!this.contextOpen}}
            >
              Backlinks &amp; Context
            </button>
            <button
              type="button"
              class="primary"
              data-action="run-with-harness"
              @click=${()=>this.openTrigger(this.activePage?.page?.skill??e.pageId.split("/")[1]??"",e.pageId,"run")}
            >
              Run with Harness…
            </button>
            <button
              class="toggle-raw"
              @click=${()=>{this.rawMode=!this.rawMode}}
            >
              ${this.rawMode?"Page view":"Raw Markdown"}
            </button>
            ${this.rawMode?o`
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
                  @input=${s=>{this.rawContent=s.target.value}}
                ></textarea>
              </div>
            `:o`
              <escurel-page-as-ui
                .model=${this.activePageModel}
                .hideViewToggle=${!0}
                @escurel-message=${this.onPageMessage}
              ></escurel-page-as-ui>
            `}
      </main>
    `}renderContextRail(){let e=this.buildContextDetails(),t=this.neighbours?.inbound??[],s=this.neighbours?.outbound??[],i=this.activePage,a=this.activeView,d=a.kind==="skill"?this.skills.find(l=>l.id===a.skillId):void 0;return o`
      <aside class="pane-context" aria-label="Context rail">
        <div class="context-drawer-head">
          <strong>Context</strong>
          <button
            type="button"
            data-action="close-context"
            @click=${()=>{this.contextOpen=!1}}
          >
            Close
          </button>
        </div>
        ${e?o`<escurel-details .shown=${e}></escurel-details>`:o`
              <div class="context-card">
                <h3>
                  ${a.kind==="draft"?"Draft context":a.kind==="skill"?"Skill context":"Workspace"}
                </h3>
                <dl class="meta-dl">
                  ${a.kind==="draft"&&this.activeDraft?o`
                        <dt>Target</dt>
                        <dd>${this.activeDraft.target_page_id}</dd>
                        <dt>Status</dt>
                        <dd>${this.activeDraft.status}</dd>
                        <dt>Author</dt>
                        <dd>${this.activeDraft.author}</dd>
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

        ${i?.page?o`
              <div class="context-card">
                <h3>Provenance</h3>
                <dl class="meta-dl">
                  <dt>Skill</dt>
                  <dd>${i.page.skill}</dd>
                  <dt>Review</dt>
                  <dd>${this.skills.find(l=>l.id===i.page?.skill)?.autonomy??"review"}</dd>
                  ${i.content_sha256?o`<dt>SHA-256</dt>
                        <dd>${i.content_sha256.slice(0,16)}</dd>`:c}
                </dl>
              </div>
            `:c}

        <div class="context-card">
          <h3>Backlinks (${t.length})</h3>
          ${t.length?o`
                <ul class="list">
                  ${t.map(l=>o`
                      <li>
                        <button
                          class="edge-link"
                          title=${l.page_id}
                          @click=${()=>{this.contextOpen=!1,this.openPage(l.page_id)}}
                        >
                          <span class="item-stack">
                            <span class="item-title">← ${this.resolvePageTitle(l.page_id,l.title)}</span>
                            <span class="item-sub">${l.page_id}</span>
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
                  ${s.map(l=>o`
                      <li>
                        <button
                          class="edge-link"
                          title=${l.page_id}
                          @click=${()=>{this.contextOpen=!1,this.openPage(l.page_id)}}
                        >
                          <span class="item-stack">
                            <span class="item-title">→ ${this.resolvePageTitle(l.page_id,l.title)}</span>
                            <span class="item-sub">${l.page_id}</span>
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
    `}};u([f({attribute:!1})],R.prototype,"transport",2),u([f({type:String})],R.prototype,"initialPageId",2),u([f({type:String})],R.prototype,"initialSkillId",2),u([f({type:String})],R.prototype,"initialDraftId",2),u([h()],R.prototype,"skills",2),u([h()],R.prototype,"instancesBySkill",2),u([h()],R.prototype,"expandedSkills",2),u([h()],R.prototype,"drafts",2),u([h()],R.prototype,"canListDrafts",2),u([h()],R.prototype,"searchQuery",2),u([h()],R.prototype,"searchHits",2),u([h()],R.prototype,"searching",2),u([h()],R.prototype,"activeView",2),u([h()],R.prototype,"activePage",2),u([h()],R.prototype,"activePageModel",2),u([h()],R.prototype,"activeDraft",2),u([h()],R.prototype,"activeDraftDiff",2),u([h()],R.prototype,"neighbours",2),u([h()],R.prototype,"contextOpen",2),u([h()],R.prototype,"rawMode",2),u([h()],R.prototype,"rawContent",2),u([h()],R.prototype,"saving",2),u([h()],R.prototype,"statusMessage",2),u([h()],R.prototype,"errorMessage",2),u([h()],R.prototype,"loaded",2),u([h()],R.prototype,"runtimes",2),u([h()],R.prototype,"triggerOpen",2),u([h()],R.prototype,"triggerSkill",2),u([h()],R.prototype,"triggerPageId",2),u([h()],R.prototype,"triggerMode",2);function mn(n){return{id:n||"page",description:"",required_frontmatter:[],optional_frontmatter:[],is_event_typed:!1,visibility:"public",owner_field:null,backend:{kind:"git"},capabilities:{writable:!0,granularity:"page",search:"hybrid",supports_crdt:!1},layer:"overlay",autonomy:"review"}}customElements.get("escurel-knowledge-explorer")||customElements.define("escurel-knowledge-explorer",R);var vn=[{kind:"tool_call",glyph:"\u2192",word:"Tool call",plural:"Tool calls"},{kind:"tool_result",glyph:"\u2190",word:"Result",plural:"Results"},{kind:"message",glyph:"\xB6",word:"Message",plural:"Messages"},{kind:"error",glyph:"!",word:"Error",plural:"Errors"},{kind:"command",glyph:"$",word:"Command",plural:"Commands"}],fn=new Map(vn.map(n=>[n.kind,n])),xe=class extends y{constructor(){super(...arguments);this.hiddenKinds=new Set}static{this.styles=[_,k`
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
      </p>`;if(e.records.length===0)return o`<p class="transcript-empty" role="status">The transcript is empty.</p>`;let t=this.shown(e.records),s=this.cursor!==void 0,i=s?t.slice(0,this.cursor+1):t,a=s?t[this.cursor]:void 0,d=new Set(e.records.map(l=>l.attempt)).size;return o`
      <div class="toolbar">
        <div class="kinds" role="group" aria-label="Show kinds">
          ${vn.map(({kind:l,plural:p})=>{let g=e.records.filter(m=>m.kind===l).length;return g?o`<button
                  class="kind-filter"
                  aria-pressed=${this.hiddenKinds.has(l)?"false":"true"}
                  @click=${()=>this.toggle(l)}
                >
                  ${p} (${g})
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
                    ${fn.get(a.kind).word}</span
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
              @keydown=${l=>this.onKey(l,t.length)}
            >
              ${i.map(l=>{let p=fn.get(l.kind);return o`<li
                  class="record ${l.kind==="error"?"error":""}"
                  data-kind=${l.kind}
                  aria-current=${a&&a.i===l.i?"step":c}
                >
                  <span class="offset"
                    >${l.offsetMs!==void 0?`+${Bt(l.offsetMs,{tenths:!0})}`:""}</span
                  >
                  <span class="kind"
                    ><span class="glyph" aria-hidden="true">${p.glyph}</span>${p.word}</span
                  >
                  ${l.name?o`<span class="name" title=${l.digest??""}>${l.name}</span>`:c}
                  ${d>1||l.attempt>1?o`<span class="when">attempt ${l.attempt}</span>`:c}
                  <span class="summary">${l.summary}</span>
                </li>`})}
            </ol>`}
    `}};u([f({attribute:!1})],xe.prototype,"state",2),u([h()],xe.prototype,"hiddenKinds",2),u([h()],xe.prototype,"cursor",2);customElements.define("escurel-run-transcript",xe);function bn(n){if(n<1024)return`${n} B`;let r=e=>String(Math.round(e*10)/10);return n<1024*1024?`${r(n/1024)} KB`:`${r(n/(1024*1024))} MB`}function xn(n){if(n<1)return"< 1 ms";if(n<1e3)return`${Math.round(n)} ms`;let r=n/1e3;if(r<60)return`${Math.round(r*10)/10} s`;let e=Math.round(r);return`${Math.floor(e/60)} min ${e%60} s`}var Ci={list_inbox:"Read the inbox",list_events:"Read events",list_instances:"Looked up records",list_skills:"Read the skills",query_instance:"Queried records",expand:"Opened a page",read_page:"Read a page",search:"Searched",resolve:"Followed a link",neighbours:"Looked at related pages",create_draft:"Proposed a change",update_page:"Changed a page",capture_event:"Filed an event",assign_event:"Handed an event on",apply_op:"Edited a page",close_session:"Saved its edits",report_progress:"Reported progress"};function Ei(n){let r=Ci[n];if(r)return r;let e=n.replace(/[_-]+/g," ").trim();return e?e.charAt(0).toUpperCase()+e.slice(1):"Tool call"}var Ii="The gateway records the size and timing of each call, not its arguments or its result.",Ai="Open a step to see what it asked and what came back. Both are shortened, and credentials are removed.";function $n(n){return n.some(r=>r.argsSummary||r.resultSummary)?Ai:Ii}function yn(n){if(!n)return"";try{return JSON.stringify(JSON.parse(n),null,2)}catch{return n}}function kn(n){if(n<=0)return"0";if(n<1e3)return`${Math.round(n)} ms`;if(n<6e4)return`${Math.round(n/100)/10} s`;let r=Math.round(n/1e3),e=Math.floor(r/60),t=r%60;return t===0?`${e} min`:`${e} min ${t} s`}var Mi=1,Pi=90,wn=[1,2,5,10,20,50,100,200,500,1e3,2e3,5e3,1e4,15e3,3e4,6e4,12e4,3e5,6e5,18e5,36e5],Li=1e4,Fi=5;function Nt(n){let r=n.map(e=>q(e.at)?.getTime());if(!(n.length===0||r.some(e=>e===void 0)))return r}function Ht(n){return n.length>1&&n.every(r=>r===n[0])}function _n(n,r,e){let t=Math.min(...n),s=q(e)?.getTime();if(s===void 0||s>=t)return t;let i=Math.max(...r.map((d,l)=>n[l]+d.durationMs));return t-s>Math.max(Li,(i-t)*Fi)?t:s}function Rn(n,r){let e=Nt(n);if(!e||Ht(e))return;let t=_n(e,n,r),s=Math.max(...n.map((i,a)=>e[a]+i.durationMs));return{zero:t,totalMs:Math.max(s-t,1)}}function Tn(n){let r=Nt(n);return r&&Ht(r)?`All ${n.length} steps ran within the same second.`:void 0}function Sn(n,r){let e=Rn(n,r);if(!e)return;let t=wn.find(i=>e.totalMs/i<=5)??wn.at(-1),s=[];for(let i=0;i<=e.totalMs;i+=t){let a=i/e.totalMs*100;a<=Pi&&s.push({percent:a,label:kn(i)})}return{totalMs:e.totalMs,ticks:s,endLabel:kn(e.totalMs)}}function Cn(n,r){let e=Nt(n),t=q(r)?.getTime(),s=t!==void 0&&e&&!Ht(e)?_n(e,n,r):t,i=n.reduce((d,l)=>Math.max(d,l.durationMs),0),a=Rn(n,r);return n.map(d=>{let l=q(d.at)?.getTime(),p=d.status==="error"||d.status==="rejected",g=i>0?Math.round(d.durationMs/i*100):0,m=0,x=g;return a&&l!==void 0&&(x=Math.min(100,Math.max(d.durationMs/a.totalMs*100,Mi)),m=Math.min((l-a.zero)/a.totalMs*100,100-x)),{seq:d.seq,tool:d.tool,label:Ei(d.tool),outcome:d.status==="error"?"failed":d.status,failed:p,detail:d.errorCode??"",offset:s!==void 0&&l!==void 0?`+${xn(Math.max(0,l-s))}`.replace("+< 1 ms","+0 ms"):"",duration:xn(d.durationMs),barPercent:g,leftPercent:m,widthPercent:x,sizes:`sent ${bn(d.bytes.request)} \xB7 received ${bn(d.bytes.response)}`,args:yn(d.argsSummary),result:yn(d.resultSummary)}})}var En={ATTRIBUTE:1,CHILD:2,PROPERTY:3,BOOLEAN_ATTRIBUTE:4,EVENT:5,ELEMENT:6},In=n=>(...r)=>({_$litDirective$:n,values:r}),pt=class{constructor(r){}get _$AU(){return this._$AM._$AU}_$AT(r,e,t){this._$Ct=r,this._$AM=e,this._$Ci=t}_$AS(r,e){return this.update(r,e)}update(r,e){return this.render(...e)}};var Wt=class extends pt{constructor(e){super(e);this.prev=new Map;if(e.type!==En.ELEMENT)throw new Error("cspStyle() can only be used in element position (<div ${cspStyle(...)}>).")}render(e){return W}update(e,[t]){let i=e.element.style,a=new Map;for(let[d,l]of Object.entries(t))l==null||l===""||a.set(d,String(l));for(let d of this.prev.keys())a.has(d)||i.removeProperty(d);for(let[d,l]of a)this.prev.get(d)!==l&&i.setProperty(d,l);return this.prev=a,W}},N=In(Wt);var Oi=n=>n.slice(-6);function An(n){let r=n.targetPageId?z(n.targetPageId):"";return{title:n.skill&&r?`${n.skill} on ${r}`:n.skill||`Run ${Oi(n.runId)}`,id:n.runId}}var Bi=new Set(["processed","failed","dead_letter","cancelled"]);function Mn(n,r){return n==="in_progress"&&Bi.has(r)?"unfinished":n}var ht=n=>Math.round(n).toLocaleString("en-US");function Pn(n){let r=(e,t)=>`${e.toFixed(1).replace(/\.0$/,"")}${t}`;return n<1e3?String(Math.round(n)):n<1e6?r(n/1e3,"k"):r(n/1e6,"M")}function Di(n){return n===0?"$0":n>=1?`$${n.toFixed(2)}`:`$${Number(n.toPrecision(2))}`}var zi="cost unavailable";function Ln(n){let r=n.costUsd!==void 0?Di(n.costUsd):zi,e=n.model?`model ${n.model}`:void 0,t=`${ht(n.inputTokens)} input tokens`,s=`${ht(n.outputTokens)} output tokens`;return{text:[`${Pn(n.inputTokens)} in`,`${Pn(n.outputTokens)} out`,r].filter(Boolean).join(" \xB7 "),label:`Cost: ${[t,s,r,e].filter(Boolean).join(", ")}`,title:[`Input ${ht(n.inputTokens)} tokens`,`output ${ht(n.outputTokens)} tokens`,r,e].filter(Boolean).join(" \xB7 ")}}var Ni={completed:"\u2713",in_progress:"\u25D0",pending:"\u25CB",blocked:"!",unfinished:"\u25CC"},Hi=n=>{switch(rn(n)){case"check":return re();case"sync":return me();case"cross":return tt();default:return ge()}},D=class extends y{constructor(){super(...arguments);this.tab="details";this.steerText="";this.steerPending=!1;this.transcriptAsked=!1;this.loadingMore=!1;this.controlPending=!1}static{this.styles=[_,lt,k`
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
    `]}willUpdate(e){e.has("view")&&(this.loadingMore=!1,this.confirming=void 0,this.releaseControls(),this.transcriptAsked&&this.transcript?.status==="pending"&&this.view&&this.view.status!=="running"&&this.send({type:"load-transcript"})),e.has("steerReply")&&this.steerReply&&(this.steerPending=!1,this.steerReply.sent&&(this.steerText=""))}openTab(e,t=!1){this.tab=e,e==="transcript"&&!this.transcriptAsked&&(this.transcriptAsked=!0,this.transcript={status:"loading"},this.send({type:"load-transcript"})),t&&this.updateComplete.then(()=>this.renderRoot.querySelector(`#tab-${e}`)?.focus())}onTabKey(e){let t=e.key==="ArrowRight"||e.key==="ArrowLeft"?this.tab==="details"?"transcript":"details":e.key==="Home"?"details":e.key==="End"?"transcript":void 0;t&&(e.preventDefault(),this.openTab(t,!0))}sendSteer(){if(this.steerPending)return;let e=Ee(this.steerText);this.steerProblem=e,!e&&(this.steerPending=!0,this.steerReply=void 0,this.send({type:"steer",text:this.steerText}))}heldBySection(e){let t=e.heldBy;if(!t)return c;let s=Ot(t.until);return o`<div data-testid="run-held-by">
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
        @input=${i=>{this.steerText=i.target.value,this.steerProblem&&(this.steerProblem=Ee(this.steerText))}}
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
          >${s.toLocaleString("en-US")} / ${Tt.toLocaleString("en-US")}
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
              #${t.n}${t.requestedBy?o` · from ${t.requestedBy}`:c}${t.at?o` · ${be(t.at)}`:c}
            </div>
            <pre class="injection-text">${t.text}</pre>
          </div>`)}
    </section>`:c}disconnectedCallback(){clearTimeout(this.pendingTimer),super.disconnectedCallback()}releaseControls(){clearTimeout(this.pendingTimer),this.controlPending=!1}axis(e){let t=Sn(e.calls,e.startedAt);if(!t){let s=Tn(e.calls);return s?o`<p class="trace-same-time">${s}</p>`:c}return o`<div class="trace-axis" aria-hidden="true">
      ${t.ticks.map((s,i)=>o`<span class="tick ${i===0?"first":""}" ${N({left:`${s.percent}%`})}
            >${s.label}</span
          >`)}
      <span class="axis-end">${t.endLabel}</span>
    </div>`}onControl(e,t){if(!(!t.enabled||this.controlPending)){if(ie(t.action)&&this.confirming!==t.action){this.confirming=t.action;return}this.confirming=void 0,this.controlPending=!0,clearTimeout(this.pendingTimer),this.pendingTimer=setTimeout(()=>this.releaseControls(),5e3),t.action==="fix-skill"&&e.skill?this.send({type:"view-skill",skill:e.skill}):this.send({type:"run-control",action:t.action,runId:e.runId})}}loadMore(e){this.loadingMore||(this.loadingMore=!0,this.requestUpdate(),this.send({type:"load-more-calls",after:e}))}send(e){this.dispatchEvent(new CustomEvent("escurel-message",{detail:e,bubbles:!0,composed:!0}))}controlHint(e){let t=(e.controls??[]).find(s=>!s.enabled&&s.disabledReason)?.disabledReason;return t?o`<p class="control-hint" id="control-hint">${t}</p>`:c}render(){if(this.error)return o`
        <div class="status-message error" role="alert">
          ${this.error.message}
          ${this.error.canReconnect?o`<button class="reconnect" @click=${()=>this.send({type:"refresh"})}>
                  Reconnect
                </button>`:o`<span>Close this panel and open the run again.</span>`}
        </div>
      `;let e=this.view;return e?o`
      <header>
        <h1>${An(e).title}</h1>
        <span class="chip status-chip ${e.tone}"
          >${Hi(e.status)}${nt(e.status)}</span
        >
        ${e.usage?(()=>{let t=Ln(e.usage);return o`<span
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
        ${this.confirming&&ie(this.confirming)?ct(ie(this.confirming),()=>{let t=(e.controls??[]).find(s=>s.action===this.confirming);t&&this.onControl(e,t)},()=>this.confirming=void 0):c}
      </header>
      ${e.failure?o`<div class="failure-banner" role="alert">
              <strong>${e.status==="dead_letter"?"Gave up:":"Failed:"}</strong>
              ${e.failure}
            </div>`:c}
      <div class="meta">
        <span>${Jr(e)}</span>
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
        <p>${e.skillRevisionUnavailable}</p>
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
    `:o`<div class="status-message" role="status">Loading run…</div>`}outputsSection(e){let t=new Set,s=[...e.calls].reverse().filter(p=>{let g=p.output;return g?!g.draftId||g.disposition==="unconfirmed"?!0:t.has(g.draftId)?!1:(t.add(g.draftId),!0):!1}).reverse(),i=s.filter(p=>p.output?.disposition==="committed").length,a=s.filter(p=>p.output?.disposition==="proposed"&&!p.output.currentUnavailable).length,d=s.filter(p=>p.output?.disposition==="discarded").length,l=s.filter(p=>p.output?.disposition==="unconfirmed").length;return o`<section class="outputs" aria-label="Outputs">
      <h2>Outputs</h2>
      <p>
        ${s.length?o`Recorded: ${i} committed ${i===1?"change":"changes"};
              ${a} ${a===1?"draft":"drafts"} awaiting review; ${d}
              discarded; ${l} unconfirmed`:"No recorded outputs \u2014 outcome unknown"}
      </p>
      ${s.map(p=>o`<div>
            ${p.output.disposition} ·
            ${p.output.draftId||(p.output.branch?p.output.basePageId:p.output.pageId)?o`<button
                    class="link output-link"
                    @click=${()=>this.send({type:"open-output",seq:p.seq})}
                  >
                    ${p.output.draftId?"Review":p.output.branch?"Open current base page":"Open current page"}
                    ${z((p.output.branch?p.output.basePageId:p.output.pageId)??p.output.draftId)}
                  </button>`:p.output.currentUnavailable?"Recorded outcome; current page or draft unavailable":p.output.branch?"Current base page unavailable":"Unconfirmed tool outcome"}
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
                        >${be(t.startedAt)||"\u2014"} →
                        ${be(t.endedAt)||"\u2014"}</span
                      ><span>· ${hn(t.startedAt,t.endedAt)||"\u2014"}</span
                      ><span>· ${t.outcome}</span>
                    </div>
                    ${t.error?o`<div class="attempt-error">${t.error}</div>`:c}
                  </div>
                `):o`<p class="muted">${en(e.status)}</p>`}
      </section>
      ${this.injectionsSection(e)}
      <section aria-label="Plan">
        <h2>Plan</h2>
        ${e.plan.length?e.plan.map(t=>{let s=Mn(t.status,e.status);return o`
                  <div class="plan-step ${s}">
                    <span class="glyph" aria-hidden="true">${Ni[s]}</span
                    ><span>${t.step}</span
                    ><span class="step-status"
                      >${s==="unfinished"?"not finished":s.replace("_"," ")}</span
                    >
                  </div>
                `}):o`<p class="muted">${tn(e.status)}</p>`}
      </section>
      <section aria-label="What the agent did">
        <h2>What the agent did</h2>
        ${e.calls.length?o`<p class="timeline-note">
                Each bar shows when a step ran and how long it took. ${$n(e.calls)}
              </p>`:c}
        ${this.axis(e)}
        ${e.calls.length?Cn(e.calls,e.startedAt).map(t=>o`
                  <details class="tool-call ${t.failed?"failed":""}">
                    <summary>
                      <span class="call-seq">${t.seq}</span>
                      <span class="call-tool" title=${t.tool}>${t.label}</span>
                      <span class="call-outcome ${t.failed?"call-error":""}"
                        >${t.failed?"\u2715 ":"\u2713 "}${t.outcome}${t.detail?o` · ${t.detail}`:c}</span
                      >
                      <span class="call-duration">${t.duration}</span>
                      ${t.offset?o`<span class="call-offset">${t.offset}</span>`:c}
                      <span class="call-bar" aria-hidden="true"
                        ><span ${N({left:`${t.leftPercent}%`,width:`${t.widthPercent}%`})}></span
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
    </div>`}};u([f({attribute:!1})],D.prototype,"view",2),u([f({attribute:!1})],D.prototype,"error",2),u([f({attribute:!1})],D.prototype,"transcript",2),u([f({attribute:!1})],D.prototype,"steerReply",2),u([h()],D.prototype,"tab",2),u([h()],D.prototype,"steerText",2),u([h()],D.prototype,"steerProblem",2),u([h()],D.prototype,"steerPending",2),u([h()],D.prototype,"controlPending",2),u([h()],D.prototype,"confirming",2);customElements.define("escurel-run-detail",D);var Wi={event:L`<path d="M9 1.5 3.5 9H8l-1 5.5L12.5 7H8z" />`,cascade:L`<path d="M3 2.5v4.5a2.5 2.5 0 0 0 2.5 2.5H12" /><path d="m9.5 7 2.5 2.5-2.5 2.5" />`,run:L`<circle cx="8" cy="8" r="6" /><path d="M6.8 5.6v4.8L10.6 8z" />`,changeset:L`<circle cx="4.5" cy="3.5" r="1.5" /><circle cx="4.5" cy="12.5" r="1.5" /><circle cx="11.5" cy="12.5" r="1.5" /><path d="M4.5 5v6M11.5 11V6.5A2 2 0 0 0 9.5 4.5H7.5" />`,page:L`<path d="M4 1.5h5l3 3v10H4z" /><path d="M9 1.5v3h3M6 8h4M6 10.5h4" />`};function Fn(n){return L`<svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">${Wi[n]}</svg>`}function On(){return L`<svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false"><circle cx="8" cy="5" r="2.6" /><path d="M2.8 14c.6-3 2.7-4.4 5.2-4.4s4.6 1.4 5.2 4.4" /></svg>`}var Oc=.4,Bc=2.5;function Bn(n){return Math.min(2.5,Math.max(.4,n))}function Vt(n,r,e){let t=Bn(e);if(n.zoom===0)return{x:n.x,y:n.y,zoom:t};let s=t/n.zoom;return{x:r.x-(r.x-n.x)*s,y:r.y-(r.y-n.y)*s,zoom:t}}function Dn(n,r,e=0,t=2.5){if(n.width<=0||n.height<=0||r.width<=0||r.height<=0)return{x:0,y:0,zoom:1};let s=Math.max(1,r.width-e*2),i=Math.max(1,r.height-e*2),a=s/n.width,d=i/n.height,l=Math.min(t,Bn(Math.min(a,d))),p=n.width*l,g=n.height*l;return{x:(r.width-p)/2,y:(r.height-g)/2,zoom:l}}function zn(n,r,e,t=0){let s=r.x*n.zoom+n.x,i=(r.x+r.width)*n.zoom+n.x,a=r.y*n.zoom+n.y,d=(r.y+r.height)*n.zoom+n.y,l=t,p=e.width-t,g=t,m=e.height-t,x=n.x,b=n.y;return s<l?x=n.x+(l-s):i>p&&(x=n.x-(i-p)),a<g?b=n.y+(g-a):d>m&&(b=n.y-(d-m)),{x,y:b,zoom:n.zoom}}function Nn(n,r){let e;n.kind==="run"?e="run":n.kind==="changeset"?e="changeset":n.kind==="draft"?e="page":e=n.id===r?"event":"cascade";let t=e==="page"?n.skill:e==="run"&&n.pageId?`on ${z(n.pageId,n.skill)}`:void 0;return{type:e,label:e,icon:e,accent:e,...t?{qualifier:t}:{}}}function Hn(n){switch(n){case"processed":return{text:"done",icon:"check"};case"promoted":return{text:"applied",icon:"check"};case"inbox":return{text:"waiting",icon:"clock"};case"open":return{text:"open",icon:"clock"};case"planned":return{text:"plan ready",icon:"clock"};case"running":return{text:"running",icon:"sync"};case"failed":return{text:"failed",icon:"cross"};case"dead_letter":return{text:"gave up",icon:"cross"};case"cancelled":return{text:"cancelled",icon:"cross"};case"discarded":return{text:"discarded",icon:"cross"};default:return{text:n.replaceAll("_"," "),icon:"none"}}}function Wn(n){switch(n){case"processed":case"promoted":return"ok";case"failed":case"dead_letter":case"cancelled":case"discarded":return"bad";case"inbox":case"open":case"planned":case"running":return"wait";default:return"neutral"}}var Vn=n=>n<.85;function Vi(n){let r=n.lanes.map(t=>t.y).sort((t,s)=>t-s),e=t=>{let s=0;return r.forEach((i,a)=>{t.y+t.height/2>=i&&(s=a)}),s};return n.nodes.filter(t=>!t.hidden).map(t=>({n:t,lane:e(t)})).sort((t,s)=>t.lane-s.lane||t.n.x-s.n.x||t.n.y-s.n.y).map(t=>t.n)}function qn(n,r){let e=Vi(r);if(e.length===0)return;let t=new Map(n.nodes.map(a=>[a.id,a])),s=e.find(a=>t.get(a.id)?.needsYou);return s?s.id:(e.find(a=>a.id===n.rootEventId)??e[0])?.id}var Ut=(n,r,e)=>Math.min(e,Math.max(r,n)),qt=24;function Un(n,r,e){let{width:t,height:s}=n.bounds,i=t>e.width,a=e.height>0&&s>e.height,d=r?n.nodes.find(m=>m.id===r):void 0;if(!d||!i&&!a)return{x:0,y:0,zoom:1};let l=0;if(i){let m=n.nodes.filter(M=>!M.hidden&&M.x<d.x).reduce((M,H)=>M===void 0||H.x>M?H.x:M,void 0),x=d.x-qt,b=m!==void 0?m-qt:void 0,$=b!==void 0&&d.x+d.width+qt-b<=e.width;l=Ut(-($?b:x),e.width-t,0)}let p=d.y+d.height/2,g=a?Ut(e.height/2-p,e.height-s,0):0;return{x:l,y:g,zoom:1}}function jn(n,r,e){let t=(s,i,a)=>{let d=s*n.zoom;if(i<=0||d<=i)return;let l=i/d;return{size:l,pos:Ut(-a/d,0,1-l)}};return{h:t(r.width,e.width,n.x),v:t(r.height,e.height,n.y)}}function Kn(n,r,e){if(e<=0)return 0;let t=new Set(n.nodes.filter(i=>!i.hidden).map(i=>i.x)),s=0;for(let i of t)i*r.zoom+r.x>=e&&(s+=1);return s}var ji=40,B=class extends y{constructor(){super(...arguments);this.clock=()=>new Date;this.focusedNodeId="";this.selectedNodeId="";this.hoveredNodeId="";this.viewport={x:0,y:0,zoom:1};this.isPanning=!1;this.firstViewApplied=!1;this.areaSize={width:0,height:0};this.panStart={x:0,y:0};this.viewportStart={x:0,y:0}}static{this.styles=[_,k`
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
    `]}willUpdate(e){if(e.has("view")&&this.view?.rootEventId!==this.lastRootEventId&&(this.lastRootEventId=this.view?.rootEventId,this.firstViewApplied=!1),this.selectedNodeId&&(e.has("view")||e.has("layout"))&&!this.view?.nodes.some(t=>t.id===this.selectedNodeId)&&(this.selectedNodeId=""),e.has("focus")||e.has("layout")){let t=this.layout?.nodes.filter(i=>!i.hidden)??[];t.some(i=>i.id===this.focusedNodeId)||(this.focusedNodeId=this.focus?.first&&t.some(i=>i.id===this.focus?.first)?this.focus.first:t[0]?.id??"")}}updated(){let e=this.shadowRoot?.querySelector(".canvas-area")??void 0;if(this.observeArea(e),this.firstViewApplied||!this.layout||!this.view||!e||!e.clientWidth)return;this.firstViewApplied=!0;let t=Un(this.layout,qn(this.view,this.layout),{width:e.clientWidth,height:e.clientHeight});queueMicrotask(()=>{this.viewport=t})}observeArea(e){if(e===this.observedArea||(this.resizeObserver?.disconnect(),this.observedArea=e,!e))return;let t=()=>{let s=this.observedArea;s&&(s.clientWidth!==this.areaSize.width||s.clientHeight!==this.areaSize.height)&&(this.areaSize={width:s.clientWidth,height:s.clientHeight})};queueMicrotask(t),typeof ResizeObserver<"u"&&(this.resizeObserver=new ResizeObserver(t),this.resizeObserver.observe(e))}disconnectedCallback(){this.resizeObserver?.disconnect(),this.resizeObserver=void 0,this.observedArea=void 0,super.disconnectedCallback()}selectNode(e){this.selectedNodeId=e,this.focusedNodeId=e,this.panToFocusedNode()}focusNode(e){this.focusedNodeId=e,this.panToFocusedNode(),this.updateComplete.then(()=>{this.shadowRoot?.querySelector(`.card[data-node-id="${e}"]`)?.focus()})}panToFocusedNode(){let e=this.layout?.nodes.find(s=>s.id===this.focusedNodeId),t=this.shadowRoot?.querySelector(".canvas-area");if(e&&t){let s={width:t.clientWidth||800,height:t.clientHeight||600};this.viewport=zn(this.viewport,e,s,20)}}renderChip(e){let t=Hn(e.text),s=t.icon==="check"?re():t.icon==="cross"?tt():t.icon==="sync"?me():t.icon==="clock"?rt():c;return o`<span class="chip ${e.tone} state-${Wn(e.text)}" title=${e.text}
      >${s}${t.text}</span
    >`}fit(){if(!this.layout)return;let e=this.shadowRoot?.querySelector(".canvas-area"),t={width:e?.clientWidth||800,height:e?.clientHeight||600},s=Dn(this.layout.bounds,t,20,1);this.viewport={...s,y:Math.min(s.y,ji)}}zoomBy(e){let t=this.shadowRoot?.querySelector(".canvas-area"),s={x:(t?.clientWidth||800)/2,y:(t?.clientHeight||600)/2};this.viewport=Vt(this.viewport,s,this.viewport.zoom*e)}send(e){this.dispatchEvent(new CustomEvent("escurel-message",{detail:e,bubbles:!0,composed:!0}))}handlePointerDown(e){let t=e.target;t.closest(".card")||t.closest(".toolbar")||t.closest("button")||(this.isPanning=!0,this.panStart={x:e.clientX,y:e.clientY},this.viewportStart={x:this.viewport.x,y:this.viewport.y},e.currentTarget.setPointerCapture(e.pointerId))}handlePointerMove(e){if(!this.isPanning)return;let t=e.clientX-this.panStart.x,s=e.clientY-this.panStart.y;this.viewport={...this.viewport,x:this.viewportStart.x+t,y:this.viewportStart.y+s}}handlePointerUp(e){if(this.isPanning){this.isPanning=!1;try{e.currentTarget.releasePointerCapture(e.pointerId)}catch{}}}handleWheel(e){e.preventDefault();let t=e.currentTarget.getBoundingClientRect(),s={x:e.clientX-t.left,y:e.clientY-t.top},i=e.deltaY<0?1.1:.9;this.viewport=Vt(this.viewport,s,this.viewport.zoom*i)}handleCardKeydown(e,t){if(e.target===e.currentTarget)switch(e.key){case"ArrowRight":{let s=this.focus?.steps[t]?.next;s&&(e.preventDefault(),this.focusNode(s));break}case"ArrowLeft":{let s=this.focus?.steps[t]?.back;s&&(e.preventDefault(),this.focusNode(s));break}case"ArrowUp":{let s=this.focus?.steps[t]?.up;s&&(e.preventDefault(),this.focusNode(s));break}case"ArrowDown":{let s=this.focus?.steps[t]?.down;s&&(e.preventDefault(),this.focusNode(s));break}case"Enter":{e.preventDefault(),this.send({type:"open-node",nodeId:t});break}case" ":{e.preventDefault(),this.selectNode(t),this.send({type:"select-node",nodeId:t});break}case"Escape":{e.preventDefault(),this.shadowRoot?.querySelector(".toolbar button")?.focus();break}case"+":case"=":{e.preventDefault(),this.zoomBy(1.25);break}case"-":case"_":{e.preventDefault(),this.zoomBy(.8);break}case"0":{e.preventDefault(),this.fit();break}}}treeLevel(e){let t=new Map(this.view?.nodes.map(a=>[a.id,a.parent])),s=1,i=new Set;for(let a=t.get(e);a&&!i.has(a);a=t.get(a))i.add(a),s+=1;return s}renderChangesetDetails(e){let t=e.changeset;if(!t||e.emphasis!=="needs-you")return c;let s=dt(t.at,this.clock()),i=[t.author,s].filter(Boolean).join(" \xB7 "),a=t.drafts.slice(0,4),d=t.drafts.length-a.length;return o`
      ${i?o`<div class="changeset-author" title="${t.at??""}">${i}</div>`:c}
      <div class="draft-list">
        ${a.map(l=>o`<button
              class="draft-entry"
              title="Open ${l.title}"
              @click=${p=>{p.stopPropagation(),this.send({type:"open-node",nodeId:l.id})}}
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
    `}renderScrollbars(){if(!this.layout)return c;let e=jn(this.viewport,this.layout.bounds,this.areaSize),t=(i,a)=>{let d=i==="h"?{left:`${a.pos*100}%`,width:`${a.size*100}%`}:{top:`${a.pos*100}%`,height:`${a.size*100}%`};return o`<div
        class="scroll-track ${i}"
        aria-hidden="true"
        @pointerdown=${l=>l.stopPropagation()}
      >
        <div
          class="scroll-thumb ${i}"
          ${N(d)}
          @pointerdown=${l=>this.startThumbDrag(l,i)}
          @pointermove=${l=>this.moveThumbDrag(l)}
          @pointerup=${()=>this.thumbDrag=void 0}
          @pointercancel=${()=>this.thumbDrag=void 0}
        ></div>
      </div>`},s=Kn(this.layout,this.viewport,this.areaSize.width);return o`${e.h?t("h",e.h):c}${e.v?t("v",e.v):c}${s>0?o`<div class="edge-fade" aria-hidden="true"></div>
            <button
              class="edge-more"
              title="Show the rest of the thread"
              @pointerdown=${i=>i.stopPropagation()}
              @click=${()=>this.panRight()}
            >
              ${s} more ${s===1?"stage":"stages"} →
            </button>`:c}`}panRight(){if(!this.layout)return;let e=this.areaSize.width||800,t=e-this.layout.bounds.width*this.viewport.zoom;this.viewport={...this.viewport,x:Math.max(t,this.viewport.x-Math.round(e*.8))}}startThumbDrag(e,t){e.stopPropagation(),this.thumbDrag={axis:t,start:t==="h"?e.clientX:e.clientY,origin:t==="h"?this.viewport.x:this.viewport.y},e.currentTarget.setPointerCapture(e.pointerId)}moveThumbDrag(e){let t=this.thumbDrag;if(!t||!this.layout)return;let s=t.axis==="h"?this.areaSize.width:this.areaSize.height,i=(t.axis==="h"?this.layout.bounds.width:this.layout.bounds.height)*this.viewport.zoom;if(s<=0)return;let a=((t.axis==="h"?e.clientX:e.clientY)-t.start)*(i/s),d=Math.min(0,s-i),l=Math.max(d,Math.min(0,t.origin-a));this.viewport=t.axis==="h"?{...this.viewport,x:l}:{...this.viewport,y:l}}renderCard(e,t,s){let i=e.id===this.focusedNodeId,a=e.id===this.selectedNodeId,d=Nn(e,this.view?.rootEventId??""),l=e.emphasis==="compact",p=e.needsYou,g=[`${d.label}: ${e.title}${d.qualifier?` (${d.qualifier})`:""}`,e.subtitle,e.state,p?`needs you: ${p.text}`:void 0].filter(Boolean).join(", "),m=l||s?[`${d.label}: ${e.title}${d.qualifier?` (${d.qualifier})`:""}`,e.subtitle,e.state,p?.text,...e.meta].filter(Boolean).join(`
`):c,x=e.subtitle&&e.subtitle!==d.label?e.subtitle:void 0,b=e.children.some($=>this.layout?.nodes.find(H=>H.id===$)?.hidden===!0);return o`
      <div
        class="card type-${d.type} ${l?"compact":""} ${p?"needs-you":""} ${a?"selected":""}"
        data-node-id="${e.id}"
        role="treeitem"
        aria-level="${this.treeLevel(e.id)}"
        aria-selected="${a?"true":"false"}"
        aria-label="${g}"
        title=${m}
        aria-expanded="${e.collapsible?b?"false":"true":c}"
        tabindex="${i?"0":"-1"}"
        ${N({left:`${t.x}px`,top:`${t.y}px`,width:`${t.width}px`,height:`${t.height}px`})}
        @click=${()=>{this.selectNode(e.id),this.send({type:"select-node",nodeId:e.id})}}
        @dblclick=${()=>this.send({type:"open-node",nodeId:e.id})}
        @pointerenter=${()=>this.hoveredNodeId=e.id}
        @pointerleave=${()=>{this.hoveredNodeId===e.id&&(this.hoveredNodeId="")}}
        @keydown=${$=>this.handleCardKeydown($,e.id)}
      >
        <div class="card-header">
          <span class="type-icon">${Fn(d.type)}</span>
          <span class="card-title" title="${e.title}">${e.title}</span>
          ${e.collapsible?o`<button
                  class="collapse-toggle"
                  aria-label="Toggle collapse ${e.title}"
                  @click=${$=>{$.stopPropagation(),this.send({type:"toggle-collapse",nodeId:e.id})}}
                >
                  ${b?"\u25B6":"\u25BC"}
                </button>`:c}
        </div>
        ${l?o`<div class="compact-line">
                <span class="type-label">${d.label}</span>
                ${d.qualifier?o`<span class="type-qualifier" title=${d.qualifier}
                        >${d.qualifier}</span
                      >`:c}
                ${e.chips.map($=>this.renderChip($))}
              </div>`:o`<div class="type-line">
                  <span class="type-label">${d.label}</span>
                  ${d.qualifier?o`<span class="type-qualifier" title=${d.qualifier}
                          >${d.qualifier}</span
                        >`:c}
                  ${x?o`<span class="card-subtitle" title="${x}">${x}</span>`:c}
                </div>
                ${p?o`<div class="needs-row">
                        <span class="needs-badge"
                          >${On()}<span class="needs-text">Needs you</span></span
                        >
                        <span class="needs-reason" title="${p.text}">${p.text}</span>
                      </div>`:c}
                ${this.renderChangesetDetails(e)}
                ${e.meta.length&&!e.changeset?.drafts.length?o`<div class="meta-lines">
                        ${e.meta.slice(0,4).map($=>o`<div class="meta-line">${$}</div>`)}
                      </div>`:c}`}
        ${l?c:o`<div class="card-footer">
                ${e.chips.map($=>this.renderChip($))}
                ${p?.reason==="approve-plan"?o`<div class="gate-actions">
                        <button
                          class="approve-btn"
                          @click=${$=>{$.stopPropagation(),this.send({type:"run-control",action:"approve",runId:e.id})}}
                        >
                          Approve plan
                        </button>
                      </div>`:p?.reason==="failed"?o`<div class="gate-actions">
                          <button
                            class="retry-btn"
                            @click=${$=>{$.stopPropagation(),this.send({type:"run-control",action:"retry",runId:e.id})}}
                          >
                            Retry
                          </button>
                        </div>`:c}
                ${e.gate?o`<div class="gate-actions">
                        <button
                          class="promote-btn"
                          aria-disabled=${e.gate.disabledReason?"true":c}
                          @click=${$=>{$.stopPropagation(),!e.gate?.disabledReason&&this.send({type:"promote",changesetId:e.gate?.changesetId,draftId:e.gate?.draftId})}}
                        >
                          ${e.kind==="changeset"?`Promote all ${e.gate.drafts}`:"Promote"}
                        </button>
                        <button
                          class="discard-btn"
                          aria-disabled=${e.gate.disabledReason?"true":c}
                          @click=${$=>{$.stopPropagation(),!e.gate?.disabledReason&&this.send({type:"discard",changesetId:e.gate?.changesetId,draftId:e.gate?.draftId})}}
                        >
                          Discard
                        </button>
                        ${e.kind==="changeset"?o`<button
                                class="review-btn"
                                @click=${$=>{$.stopPropagation(),this.send({type:"open-node",nodeId:e.id})}}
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
      `;if(!this.view||!this.layout||!this.focus)return o`<div class="status-message" role="status">Loading thread…</div>`;if(this.view.nodes.length===0)return o`<div class="status-message empty" role="status">No events in this thread.</div>`;let e=Vn(this.viewport.zoom),t=new Map(this.view.nodes.map(i=>[i.id,i])),s=this.layout.nodes.filter(i=>!i.hidden);return o`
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
          ${N({"--zoom":String(this.viewport.zoom)})}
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
              ${N({transform:`translateX(${this.viewport.x}px)`})}
            >
              ${this.layout.columnHeaders.map(i=>o`<div
                    class="column-header"
                    role="heading"
                    aria-level="2"
                    aria-label=${i.label}
                    ${N({left:`${i.x*this.viewport.zoom}px`})}
                  >
                    ${e?i.label.split("\xB7")[0].trim():i.label}
                  </div>`)}
            </div>
          </div>

          <div
            class="transformed-viewport"
            ${N({transform:`translate(${this.viewport.x}px, ${this.viewport.y}px) scale(${this.viewport.zoom})`})}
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
              ${this.layout.wires.map(i=>{let a=i.from===this.selectedNodeId||i.to===this.selectedNodeId||i.from===this.hoveredNodeId||i.to===this.hoveredNodeId;return L`<path
                  d="${i.path}"
                  class="wire ${i.style} ${a?"emphasised":""}"
                  marker-end="url(#${a?"wire-head-emphasised":"wire-head"})"
                />`})}
            </svg>

            ${this.layout.lanes.filter(i=>i.index>0).map(i=>o`
                  <div
                    class="lane-divider"
                    aria-hidden="true"
                    ${N({top:`${i.y-6}px`,width:`${this.layout.bounds.width}px`})}
                  ></div>
                  <div
                    class="lane-caption"
                    aria-hidden="true"
                    ${N({top:`${i.y-24}px`,left:`${32}px`})}
                  >
                    follow-up${i.title?o` · ${i.title}`:c}
                  </div>
                `)}
            ${s.map(i=>{let a=t.get(i.id);return a?this.renderCard(a,i,e):c})}
          </div>
          ${this.renderScrollbars()}
        </div>
      </div>
    `}};u([f({attribute:!1})],B.prototype,"view",2),u([f({attribute:!1})],B.prototype,"layout",2),u([f({attribute:!1})],B.prototype,"focus",2),u([f({attribute:!1})],B.prototype,"error",2),u([f({attribute:!1})],B.prototype,"clock",2),u([h()],B.prototype,"focusedNodeId",2),u([h()],B.prototype,"selectedNodeId",2),u([h()],B.prototype,"hoveredNodeId",2),u([h()],B.prototype,"viewport",2),u([h()],B.prototype,"isPanning",2),u([h()],B.prototype,"areaSize",2);customElements.get("escurel-thread-canvas")||customElements.define("escurel-thread-canvas",B);var jt=class extends y{constructor(){super(...arguments);this.onWikilink=e=>{e.stopPropagation(),this.emit({type:"open-wikilink",wikilink:e.detail})}}static{this.properties={state:{attribute:!1}}}static{this.styles=[_,fe,k`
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
          <div class="text md">${V(e.text)}</div>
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
    `:o`<div class="status" role="status">Loading…</div>`}};customElements.define("escurel-chat",jt);var Ki=`---
kind: instance
skill: vendor
id: nordic-freight
risk_tier: high
sla_target: "99.5%"
---
# Nordic Freight SLA Review

Linked plan: [[sop-plan::q1-2027-emea]]
Customer impact: [[account::bavaria-medtech]]
Reference contract: [Nordic Portal](https://portal.nordic-freight.example/sla)
`,Kt=50;function Gi(n){let r=/^---\r?\n([\s\S]*?)\r?\n---\r?\n?([\s\S]*)$/.exec(n);if(!r)return{entries:[],body:n};let e=r[1]??"",t=r[2]??"",s=[];for(let i of e.split(/\r?\n/)){let a=i.trim();if(!a||a.startsWith("#"))continue;let d=a.indexOf(":");d<=0||s.push({key:a.slice(0,d).trim(),value:a.slice(d+1).trim().replace(/^["']|["']$/g,"")})}return{entries:s,body:t}}function Qi(n){let r=new Set,e=[],t=s=>{for(let i of s)if(i.t==="wikilink")r.add(`[[${i.target}]]`);else if(i.t==="link"){let a=i.c.map(d=>"v"in d?d.v:"").join("");st(a,i.href)&&e.push(`Link label "${a}" differs from destination host ${Pe(i.href)}`)}else"c"in i&&Array.isArray(i.c)&&t(i.c)};for(let s of ot(n))if("c"in s&&Array.isArray(s.c))if(s.t==="quote")for(let i of s.c)"c"in i&&Array.isArray(i.c)&&t(i.c);else t(s.c);else if(s.t==="ul"||s.t==="ol")for(let i of s.items)t(i);else s.t==="table"&&(s.head.forEach(t),s.rows.forEach(i=>i.forEach(t)));return{wikilinks:[...r],linkWarnings:e}}function Yi(n){return Number.isFinite(n)?new Date(n).toISOString().replace(".000Z","Z"):"unknown"}function Xi(){let n=Date.now();return{since:new Date(n-30*864e5).toISOString(),until:new Date(n).toISOString()}}var T=class extends y{constructor(){super(...arguments);this.activeTab="markdown";this.markdownSource=Ki;this.initialQueryRef="sop-forecast";this.loading=!1;this.resolvedLinks={};this.tools=[];this.toolProfile="all";this.agents=[];this.runtimes=[];this.credentials=[];this.endpoints=[];this.endpointProbes=[];this.bindingProbes=[];this.packs=[];this.queryRef="sop-forecast";this.queryParamsText="{}";this.probingEndpoints=!1;this.probingBindings=!1;this.runningQuery=!1;this.webhookConfigured=!1;this.webhookDeliveries=[];this.loadedTabs=new Set}static{this.styles=[_,fe,k`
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
    `]}willUpdate(e){e.has("defaultToolProfile")&&(this.toolProfile=this.defaultToolProfile??"all"),e.has("initialQueryRef")&&this.initialQueryRef&&this.queryRef!==this.initialQueryRef&&(this.queryRef=this.initialQueryRef),e.has("transport")&&this.transport&&(this.toolProfile=this.defaultToolProfile??"all")}updated(e){e.has("transport")&&this.transport?(this.loadedTabs.clear(),queueMicrotask(()=>void this.bootstrap())):e.has("activeTab")&&this.transport&&queueMicrotask(()=>void this.loadTab(this.activeTab))}async bootstrap(){if(this.transport){this.loading=!0,this.error=void 0;try{this.caps=await Cr(this.transport),await this.loadTab(this.activeTab)}catch(e){this.error=e instanceof Error?e.message:String(e)}finally{this.loading=!1}}}async loadTab(e,t=!1){if(this.transport&&!(!t&&this.loadedTabs.has(e))){this.error=void 0;try{if(e==="tools")this.tools=this.transport.listToolDescriptors?await this.transport.listToolDescriptors():(await this.transport.listTools()).map(s=>({name:s})),this.loadedTabs.add(e);else if(e==="agents"&&this.caps?.hasAgents){if(this.agents=this.transport.listAgents?await this.transport.listAgents():[],this.caps.isAdmin&&this.transport.usageReport)try{this.agentUsage=await this.transport.usageReport({group_by:["agent"],...Xi()}),this.agentUsageNotice=void 0}catch(s){this.agentUsage=void 0,this.agentUsageNotice=s instanceof Error?s.message:"Run metrics require admin access."}else this.agentUsage=void 0,this.agentUsageNotice="30d run and cost metrics require an admin sign-in.";this.loadedTabs.add(e)}else if(e==="runtimes"&&this.caps?.hasRuntimes){let s=this.transport.listRuntimes?await this.transport.listRuntimes():{runtimes:[]};this.runtimes=s.runtimes??[],this.loadedTabs.add(e)}else if(e==="backends"&&this.caps?.hasBackends){let[s,i,a]=await Promise.all([this.transport.listCredentials?.().catch(()=>({credentials:[]})),this.transport.listEndpoints?.().catch(()=>({endpoints:[]})),this.transport.listPacks?.().catch(()=>({packs:[]}))]);this.credentials=s?.credentials??[],this.endpoints=i?.endpoints??[],this.packs=a?.packs??[],this.loadedTabs.add(e)}else if(e==="webhooks"&&this.caps?.hasWebhooks){let s=await this.transport.listWebhookDeliveries?.(100);this.webhookConfigured=!!s?.configured,this.webhookDeliveries=s?.deliveries??[],this.loadedTabs.add(e)}}catch(s){this.error=s instanceof Error?s.message:String(s)}}}selectTab(e){this.activeTab=e}async validateWikilinks(e){if(!this.transport||!e.length)return;let t={...this.resolvedLinks};await Promise.all(e.map(async s=>{try{let i=await this.transport.resolve(s);t[s]=i.exists?"valid":"missing"}catch{t[s]="unchecked"}})),this.resolvedLinks=t}async runEndpointProbe(){if(this.transport?.validateEndpoints){this.probingEndpoints=!0;try{let e=await this.transport.validateEndpoints();this.endpointProbes=e.endpoints??[]}catch(e){this.error=e instanceof Error?e.message:String(e)}finally{this.probingEndpoints=!1}}}async runBindingProbe(){if(this.transport?.validateBindings){this.probingBindings=!0;try{let e=await this.transport.validateBindings();this.bindingProbes=e.bindings??[]}catch(e){this.error=e instanceof Error?e.message:String(e)}finally{this.probingBindings=!1}}}async runQueryInstance(){if(this.transport?.queryInstance){this.runningQuery=!0,this.queryError=void 0;try{let e=this.queryParamsText.trim()?JSON.parse(this.queryParamsText):{};if(!e||typeof e!="object"||Array.isArray(e))throw new Error("Parameters must be a JSON object.");let t={};for(let[s,i]of Object.entries(e))typeof i=="string"||typeof i=="number"||typeof i=="boolean"?t[s]=i:t[s]=JSON.stringify(i);this.queryResult=await this.transport.queryInstance({ref:this.queryRef.trim(),params:t})}catch(e){this.queryError=e instanceof Error?e.message:String(e)}finally{this.runningQuery=!1}}}visibleTabs(){let e=[{id:"markdown",label:"Markdown"},{id:"tools",label:"Tools"}];return this.caps?.hasAgents&&e.push({id:"agents",label:"Agents"}),this.caps?.hasRuntimes&&e.push({id:"runtimes",label:"Runtimes"}),this.caps?.hasBackends&&e.push({id:"backends",label:"Backends & Packs"}),this.caps?.hasWebhooks&&e.push({id:"webhooks",label:"Webhooks & Shadow"}),e}renderMarkdownTab(){let{entries:e,body:t}=Gi(this.markdownSource),{wikilinks:s,linkWarnings:i}=Qi(t);return o`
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
                  ${s.map(a=>{let d=this.resolvedLinks[a]??"unchecked";return o`<span class="badge mono ${d==="valid"?"ok":d==="missing"?"bad":""}">${a} · ${d}</span>`})}
                </div>`:o`<div class="muted">No wikilinks found.</div>`}
            ${i.map(a=>o`<div class="error-box">${a}</div>`)}
          </div>
          <div class="card">
            <h3>Preview</h3>
            <div class="preview-box md">${V(t)}</div>
          </div>
        </div>
      </div>
    `}renderToolsTab(){let e=Oe(this.tools,"personal"),t=Oe(this.tools,"knowledge"),s=Oe(this.tools,this.toolProfile),i=s.filter(p=>(p.scope??"agent")!=="admin"),a=s.filter(p=>p.scope==="admin"),d=(p,g)=>o`
      <div class="card">
        <h2>
          <span>${p}</span>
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
                  ${g.map(m=>o`
                    <tr>
                      <td class="mono">${m.name}</td>
                      <td>
                        <div class="badge-row">
                          <span class="badge ${m.scope==="admin"?"admin":"accent"}"
                            >${m.scope??"agent"}</span
                          >
                          ${m.annotations?.readOnlyHint?o`<span class="badge ok">read-only</span>`:c}
                          ${m.annotations?.destructiveHint?o`<span class="badge bad">destructive</span>`:c}
                          ${m.annotations?.idempotentHint?o`<span class="badge">idempotent</span>`:c}
                          ${m._meta?.ui?.resourceUri?o`<span class="badge accent">mcp-app</span>`:c}
                        </div>
                      </td>
                      <td class="muted">${m.description??""}</td>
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
      ${d("Agent Scope Tools",i)}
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
                  ${this.agents.map(t=>{let s=String(t.frontmatter.id??t.page_id),i=String(t.frontmatter.harness??"default"),a=String(t.frontmatter.model??""),d=Array.isArray(t.frontmatter.skills)?t.frontmatter.skills.map(String).join(", "):"",l=e.get(`agent:${s}`);return o`
                      <tr>
                        <td class="mono">${s}</td>
                        <td>${[i,a].filter(Boolean).join(" \xB7 ")}</td>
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
    `}renderBackendsTab(){let e=new Map(this.endpointProbes.map(a=>[a.name,a])),t=this.queryResult?.rows??[],s=t.slice(0,Kt),i=this.queryResult?.schema?.map(a=>a.name)??(s[0]?Object.keys(s[0]):[]);return o`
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
        <h3><span>Query Instance Runner</span><span class="badge">max ${Kt} rows</span></h3>
        <div class="query-form">
          <input
            class="field mono"
            aria-label="Query reference"
            placeholder="query ref (e.g. sop-forecast)"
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
                      ${i.map(d=>o`<td class="mono">${String(a[d]??"")}</td>`)}
                    </tr>`)}
                </tbody>
              </table>
              ${t.length>Kt||this.queryResult.truncated?o`<div class="muted">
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
                      <td class="mono muted">${Yi(e.at_ms)}</td>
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
    `}};u([f({attribute:!1})],T.prototype,"transport",2),u([f({type:String})],T.prototype,"activeTab",2),u([f({type:String})],T.prototype,"markdownSource",2),u([f({type:String})],T.prototype,"initialQueryRef",2),u([f({type:String})],T.prototype,"defaultToolProfile",2),u([h()],T.prototype,"caps",2),u([h()],T.prototype,"loading",2),u([h()],T.prototype,"error",2),u([h()],T.prototype,"resolvedLinks",2),u([h()],T.prototype,"tools",2),u([h()],T.prototype,"toolProfile",2),u([h()],T.prototype,"agents",2),u([h()],T.prototype,"agentUsage",2),u([h()],T.prototype,"agentUsageNotice",2),u([h()],T.prototype,"runtimes",2),u([h()],T.prototype,"credentials",2),u([h()],T.prototype,"endpoints",2),u([h()],T.prototype,"endpointProbes",2),u([h()],T.prototype,"bindingProbes",2),u([h()],T.prototype,"packs",2),u([h()],T.prototype,"queryRef",2),u([h()],T.prototype,"queryParamsText",2),u([h()],T.prototype,"queryResult",2),u([h()],T.prototype,"queryError",2),u([h()],T.prototype,"probingEndpoints",2),u([h()],T.prototype,"probingBindings",2),u([h()],T.prototype,"runningQuery",2),u([h()],T.prototype,"webhookConfigured",2),u([h()],T.prototype,"webhookDeliveries",2);customElements.get("escurel-inspector-shell")||customElements.define("escurel-inspector-shell",T);var Zi=new Set(["run-started","run-finished","run-planned","run-failed","run-cancelled","run-dead-letter","run-progress","run-heartbeat"]);function Ji(n){return n.length>6?n.slice(-6):n}function Gn(n,r){for(let s of n){let i=(s.title??"").trim().toLowerCase();if(i==="run-planned")return"planned";if(i==="run-failed")return"failed";if(i==="run-cancelled")return"cancelled";if(i==="run-dead-letter")return"failed"}let e=n.find(s=>(s.title??"").trim().toLowerCase()==="run-finished");if(e){let s=(e.status??"").trim().toLowerCase();if(s==="processed"||s==="done"||s==="ok"||s==="completed")return"done";if(s==="inbox")return"queued";if(s)return s}let t=r.trim().toLowerCase();return t==="processed"?"done":t==="inbox"?"queued":t||"unknown"}function Qn(n,r){for(let e of n){let t=(e.title??"").trim();if(t&&!Zi.has(t.toLowerCase())&&t!==r)return t}for(let e of n){let t=e.provenance?.runner;if(typeof t?.skill=="string"&&t.skill.trim()&&!t.skill.startsWith("escurel:"))return t.skill.trim();let s=e.provenance?.manual;if(typeof s?.skill=="string"&&s.skill.trim()&&!s.skill.startsWith("escurel:"))return s.skill.trim()}for(let e of n)if(e.label_skill&&!e.label_skill.startsWith("escurel:"))return e.label_skill;return"Run"}function eo(n){let r=new Map,e=[];for(let t of n){let s=typeof t.run_id=="string"&&t.run_id.trim()?t.run_id.trim():void 0;if(!s)continue;let i=r.get(s);i?i.push(t):(r.set(s,[t]),e.push(s))}return e.map(t=>{let s=r.get(t),i=s[0];return{runId:t,shortId:Ji(t),title:Qn(s,t),status:Gn(s,i.status||""),...i.at?{at:i.at}:{}}})}var to=new Set(["tool_call","tool_result","message","error","command"]);function ro(n){return typeof n=="string"&&to.has(n)?n:"message"}function no(n){let r=atob(n),e=Uint8Array.from(r,t=>t.charCodeAt(0));return new TextDecoder("utf-8").decode(e)}function so(n){let r=n.split(/\r?\n/).filter(t=>t.trim().length>0),e;return r.map((t,s)=>{let i={};try{let g=JSON.parse(t);g&&typeof g=="object"&&!Array.isArray(g)&&(i=g)}catch{return{i:s,kind:"message",attempt:1,summary:t.slice(0,200)}}let a=typeof i.at_ms=="number"?i.at_ms:void 0;a!==void 0&&e===void 0&&(e=a);let d=a!==void 0&&e!==void 0?Math.max(0,a-e):void 0,l=typeof i.name=="string"?i.name:typeof i.tool=="string"?i.tool:void 0,p=typeof i.summary=="string"?i.summary:typeof i.text=="string"?i.text:t.slice(0,200);return{i:s,kind:ro(i.kind),attempt:typeof i.attempt=="number"&&i.attempt>=1?i.attempt:1,...l?{name:l}:{},...typeof i.digest=="string"?{digest:i.digest}:{},summary:p,...d!==void 0?{offsetMs:d}:{}}})}function io(n){return n.map(r=>({seq:r.seq,tool:r.tool,status:r.status,errorCode:r.error_code,durationMs:r.duration_ms,bytes:{request:r.request_bytes,response:r.response_bytes},at:r.at,...r.args_summary?{argsSummary:r.args_summary}:{},...r.result_summary?{resultSummary:r.result_summary}:{},...r.output?{output:r.output}:{}}))}function Gt(n,r){return r==="failed"||r==="dead_letter"||r==="error"?"failed":n==="run"?"run":n==="event"?"event":"neutral"}function oo(n){switch(n.trim().toLowerCase()){case"running":return[{action:"cancel",label:"Cancel run",hint:"Stops the run. Work already done is kept.",enabled:!0}];case"planned":return[{action:"approve",label:"Approve plan",hint:"Runs the plan the agent wrote.",enabled:!0}];case"failed":return[{action:"retry",label:"Retry",hint:"Starts a new run. This attempt stays in history.",enabled:!0}];case"dead_letter":return[{action:"retry",label:"Retry",hint:"Starts a new run. This attempt stays in history.",enabled:!0},{action:"requeue",label:"Requeue",hint:"Puts the original event back in the queue.",enabled:!0}];case"cancelled":return[{action:"retry",label:"Retry",hint:"Starts a new run. This attempt stays in history.",enabled:!0}];default:return[]}}function ao(n){for(let r of n){let e=r.provenance?.runner;if(typeof e?.harness=="string"&&e.harness.trim())return e.harness.trim();let t=r.provenance?.manual;if(typeof t?.harness=="string"&&t.harness.trim())return t.harness.trim()}}function lo(n,r){if(typeof n?.skill=="string"&&n.skill.trim()&&!n.skill.startsWith("escurel:"))return n.skill.trim();for(let e of r){let t=e.provenance?.runner;if(typeof t?.skill=="string"&&t.skill.trim()&&!t.skill.startsWith("escurel:"))return t.skill.trim()}for(let e of r)if(e.label_skill&&!e.label_skill.startsWith("escurel:"))return e.label_skill}function co(n,r,e,t,s,i=[]){let a=r.find(M=>M.title==="run-started")??r[0],d=r.find(M=>M.title==="run-finished"),l=e.find(M=>M.id===n&&M.type==="run"),p=lo(l,r),g=typeof l?.at=="string"?l.at:void 0,m=l?.state??d?.status??a?.status??"unknown",x=ao(r),b=G(i),$=yr({status:m,harness:x,heldBy:b.harnesses.length?{harnesses:b.harnesses}:void 0});return{runId:n,...p?{skill:p}:{},...x?{harness:x}:{},status:m,tone:Gt("run",m),...a?.at??g?{startedAt:a?.at??g}:{},...d?.at?{finishedAt:d.at}:{},attempts:[],plan:[],calls:t,nextAfter:s,controls:oo(m),...$?{steer:$}:{},injections:[]}}function uo(n){return n==="run"?"run":n==="changeset"?"changeset":n==="draft"?"draft":"event"}function po(n,r,e){return n==="run"?{open:"run",runId:r.id}:n==="draft"?{open:"review",draftId:r.id}:n==="changeset"?{open:"review",changesetId:r.id}:{open:"thread",rootEventId:e}}function ho(n,r){let e=new Map;for(let v of r)e.set(v.id,v);let t=new Map;for(let v of r){let S=v.parent&&e.has(v.parent)?v.parent:null;if(S){let E=t.get(S)??[];E.push(v.id),t.set(S,E)}}let s=new Map,i=(v,S=new Set)=>{if(s.has(v))return s.get(v);if(S.has(v))return 0;S.add(v);let E=e.get(v)?.parent,P=E&&e.has(E)?i(E,S)+1:0;return s.set(v,P),P},a=r.map(v=>{let S=uo(v.type),E=v.parent&&e.has(v.parent)?v.parent:null,P=t.get(v.id)??[],O=typeof v.skill=="string"?v.skill:void 0,U=typeof v.at=="string"?v.at:void 0,J=typeof v.title=="string"&&v.title.trim()?v.title:v.id,j=[];return O&&j.push(O),U&&j.push(U),{id:v.id,kind:S,parent:E,children:P,state:v.state??null,tone:Gt(S,v.state??null),title:J,meta:j,chips:v.state?[{text:v.state,tone:Gt(S,v.state)}]:[],target:po(S,v,n),collapsible:P.length>0}}),d=new Map;for(let v of a){let S=i(v.id),E=d.get(S)??[];E.push(v),d.set(S,E)}let l=[...d.keys()].sort((v,S)=>v-S),p=220,g=48,m=96,x=24,b=32,$=48,M=[],H=new Map,F=[],Fe=$+m;for(let v of l){let S=d.get(v)??[],E=b+v*(p+g),P=v===0?"Event":v===1?"Run":`Step ${v}`;F.push({label:P,x:E}),S.forEach((O,U)=>{let J=$+U*(m+x),j={id:O.id,column:v,x:E,y:J,width:p,height:m,hidden:!1};M.push(j),H.set(O.id,j),J+m>Fe&&(Fe=J+m)})}let Qt=[];for(let v of a){if(!v.parent)continue;let S=H.get(v.parent),E=H.get(v.id);if(!S||!E)continue;let P=S.x+S.width,O=S.y+S.height/2,U=E.x,J=E.y+E.height/2,j=(P+U)/2;Qt.push({from:S.id,to:E.id,path:`M ${P} ${O} C ${j} ${O}, ${j} ${J}, ${U} ${J}`,style:v.kind==="draft"?"promoted":"solid"})}let Yt={};for(let v of a){let S=i(v.id),E=d.get(S)??[],P=E.findIndex(U=>U.id===v.id),O={};v.parent&&(O.back=v.parent),v.children[0]&&(O.next=v.children[0]),P>0&&E[P-1]&&(O.up=E[P-1].id),P>=0&&P+1<E.length&&E[P+1]&&(O.down=E[P+1].id),Yt[v.id]=O}let Yn=Math.max(420,b*2+l.length*p+Math.max(0,l.length-1)*g),Xn=M[0]?.id??n,Zn={rootEventId:n,nodes:a,columns:F.map(v=>v.label),loadingMore:!1},Jn={nodes:M,wires:Qt,bounds:{width:Yn,height:Math.max(220,Fe+32)},columnHeaders:F,lanes:[{index:0,y:$,height:Math.max(m,Fe-$)}]};return{view:Zn,layout:Jn,focus:{first:Xn,steps:Yt}}}var I=class extends y{constructor(){super(...arguments);this.initialRunId="";this.recentRuns=[];this.subTab="detail";this.loading=!1;this.discovered=!1;this.runIdInput="";this.runtimes=[];this.skills=[];this.triggerOpen=!1;this.runnerActionPending=!1;this.loadGeneration=0}static{this.styles=[_,k`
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
        padding: 10px 14px;
        display: flex;
        flex-direction: column;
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
    `]}willUpdate(e){e.has("initialRunId")&&this.initialRunId&&this.runIdInput!==this.initialRunId&&(this.runIdInput=this.initialRunId)}updated(e){this.transport&&(e.has("transport")||e.has("initialRunId"))&&(this.initialRunId?queueMicrotask(()=>void this.loadRun(this.initialRunId)):e.has("transport")&&queueMicrotask(()=>void this.discoverRuns()))}async discoverRuns(){if(this.transport){this.loading=!0,this.error=void 0;try{let[e,t]=await Promise.all([this.transport.listRuntimes?this.transport.listRuntimes().catch(()=>({runtimes:[]})):Promise.resolve({runtimes:[]}),this.transport.listSkills().catch(()=>[])]);this.runtimes=e.runtimes??[],this.skills=t;let s=[];this.transport.listEvents&&(s=(await this.transport.listEvents({label_skill:"escurel:run",newest_first:!0,limit:25}).catch(()=>({events:[],has_more:!1}))).events??[]),!s.length&&this.transport.listInbox&&(s=(await this.transport.listInbox({limit:25}).catch(()=>({events:[],has_more:!1}))).events??[]),this.recentRuns=eo(s),this.discovered=!0;let i=this.recentRuns[0]?.runId;i?(this.runIdInput=i,await this.loadRun(i)):(this.runView=void 0,this.threadView=void 0,this.threadLayout=void 0,this.threadFocus=void 0,this.transcript=void 0,this.cachedTranscript=void 0)}catch(e){this.error=e instanceof Error?e.message:String(e),this.discovered=!0}finally{this.loading=!1}}}async fetchTranscriptState(e){if(!this.transport?.fetchRunTranscript)return{status:"absent",message:"Transcripts are not exposed by this server."};try{let t=await this.transport.fetchRunTranscript(e);if(t?.blob?.bytes_base64){let s=no(t.blob.bytes_base64);return{status:"ready",records:so(s)}}return{status:"absent",message:"No transcript stored for this run."}}catch(t){let s=t instanceof Error?t.message:String(t);return s.includes("transcript_absent")?{status:"absent",message:"No transcript stored for this run."}:s.includes("transcript_expired")?{status:"expired",message:"This run transcript is past its retention window."}:s.includes("run_not_found")?{status:"not-found",message:"Transcript unavailable for this run."}:{status:"error",message:s}}}async loadRun(e){let t=e.trim();if(!this.transport||!t)return;let s=++this.loadGeneration;this.loading=!0,this.error=void 0,this.runIdInput=t,this.cachedTranscript=void 0,this.runView=void 0,this.threadView=void 0,this.threadLayout=void 0,this.threadFocus=void 0,this.transcript=void 0,this.rootEventId=void 0,this.runPageId=void 0;try{let[i,a]=await Promise.all([this.transport.listEvents?.({run_id:t})??Promise.resolve({events:[],has_more:!1}),this.transport.listRuntimes?this.transport.listRuntimes().catch(()=>({runtimes:this.runtimes})):Promise.resolve({runtimes:this.runtimes})]);if(s!==this.loadGeneration)return;this.runtimes=a.runtimes??this.runtimes;let d=i.events.find(F=>F.root_event_id)?.root_event_id??i.events[0]?.event_id;this.rootEventId=d;let l=i.events.find(F=>F.title==="run-started")??i.events[0];this.runPageId=l?.instance_page_id??i.events.find(F=>F.instance_page_id)?.instance_page_id??void 0;let p=d&&this.transport.listLineage?await this.transport.listLineage({root_event_id:d}).catch(()=>({root_event_id:d,nodes:[]})):{root_event_id:d??t,nodes:[]};if(s!==this.loadGeneration)return;let g=this.transport.getRunToolCalls?await this.transport.getRunToolCalls({run_id:t,limit:100}).catch(()=>({calls:[],next_after:null})):{calls:[],next_after:null};if(s!==this.loadGeneration)return;let m=io(g.calls??[]),x=co(t,i.events,p.nodes??[],m,g.next_after??null,this.runtimes);if(this.runView=x,d&&(p.nodes??[]).length){let F=ho(d,p.nodes);this.threadView=F.view,this.threadLayout=F.layout,this.threadFocus=F.focus}else this.threadView=void 0,this.threadLayout=void 0,this.threadFocus=void 0;let b=Qn(i.events,t),$=b!=="Run"?b:x.skill??b,M=Gn(i.events,x.status);this.recentRuns=this.recentRuns.map(F=>F.runId===t?{...F,title:$,status:M}:F);let H=await this.fetchTranscriptState(t);if(s!==this.loadGeneration)return;this.cachedTranscript=H,this.transcript=H,this.discovered=!0}catch(i){if(s!==this.loadGeneration)return;this.error=i instanceof Error?i.message:String(i)}finally{s===this.loadGeneration&&(this.loading=!1)}}async dispatchControl(e){return this.transport?this.transport.sendRunControl?this.transport.sendRunControl(e):qe(this.transport,e):{kind:"refused",message:"No transport connected."}}async runTenantControl(e){if(!this.runnerActionPending){this.runnerActionPending=!0,this.controlBanner=void 0;try{let t=await this.dispatchControl({action:e});t.kind==="refused"?this.controlBanner={tone:"error",text:t.message}:t.kind==="result"?this.controlBanner={tone:"ok",text:Ce(t.result)}:t.kind==="timeout"&&(this.controlBanner={tone:"warn",text:t.lookupFailed?"Control sent, but the answer could not be read.":"Control sent. Waiting for runner to act."})}finally{this.runnerActionPending=!1}}}async handleRunMessage(e){if(!(!e||typeof e!="object"))switch(e.type){case"load-transcript":{if(this.cachedTranscript&&this.cachedTranscript.status!=="error")this.transcript={...this.cachedTranscript};else if(this.runIdInput.trim()){let t=await this.fetchTranscriptState(this.runIdInput.trim());this.cachedTranscript=t,this.transcript=t}else this.transcript={status:"absent",message:"No run selected."};return}case"open-thread":this.subTab="thread";return;case"open-page":this.dispatchEvent(new CustomEvent("escurel-open-page",{detail:{pageId:e.pageId},bubbles:!0,composed:!0}));return;case"refresh":this.runIdInput.trim()?await this.loadRun(this.runIdInput.trim()):await this.discoverRuns();return;case"copy-run-id":this.runIdInput&&await navigator.clipboard?.writeText(this.runIdInput).catch(()=>{});return;case"copy-trace-id":await navigator.clipboard?.writeText(e.traceId).catch(()=>{});return;case"steer":{let t=this.runView?.runId??this.runIdInput.trim();if(!t)return;let s=await this.dispatchControl({action:"inject",runId:t,text:e.text}),i=kr(s);this.steerReplyState=i,this.controlBanner={tone:i.sent?"ok":"error",text:i.message};return}case"run-control":{let t=e.runId||this.runView?.runId||this.runIdInput.trim();if(e.action==="approve"){if(!this.transport?.captureEvent){this.controlBanner={tone:"error",text:"This transport does not support approving plans."};return}let a=this.runView?.skill;if(!a||a.startsWith("escurel:")){this.controlBanner={tone:"error",text:"Cannot approve plan: skill name is unavailable for this run."};return}if(!t){this.controlBanner={tone:"error",text:"Cannot approve plan: run id is unavailable."};return}try{let d=wr({skill:a,...this.runPageId?{pageId:this.runPageId}:{},planRunId:t,...this.runView?.harness?{harness:this.runView.harness}:{}}),l=await this.transport.captureEvent(d);this.controlBanner={tone:"ok",text:`Plan approved; queued event ${l.event_id}.`,...l.run_id?{newRunId:l.run_id}:{}},this.runIdInput.trim()&&await this.loadRun(this.runIdInput.trim())}catch(d){this.controlBanner={tone:"error",text:d instanceof Error?d.message:String(d)}}return}let s;if(e.action==="cancel"&&t)s={action:"cancel",runId:t};else if(e.action==="retry"&&t)s={action:"retry",runId:t};else if(e.action==="requeue"){let a=this.rootEventId;if(!a){this.controlBanner={tone:"error",text:"Cannot requeue: root event ID is unavailable for this run."};return}s={action:"requeue",eventId:a}}if(!s)return;let i=await this.dispatchControl(s);i.kind==="refused"?this.controlBanner={tone:"error",text:i.message}:i.kind==="result"?(this.controlBanner={tone:i.result.outcome==="refused"?"error":"ok",text:Ce(i.result),...i.result.newRunId?{newRunId:i.result.newRunId}:{}},this.runIdInput.trim()&&await this.loadRun(this.runIdInput.trim())):i.kind==="timeout"&&(this.controlBanner={tone:"warn",text:i.lookupFailed?"Request sent, but the answer could not be read.":"Request sent. The runner acts on it as it polls."});return}default:return}}render(){let e=!this.loading&&!this.runView&&this.discovered,t=!!(this.threadView&&this.threadLayout&&this.threadFocus),s=G(this.runtimes),i=s.onlineCount>0;return o`
      <header class="runs-header">
        <span class="title">Runs ${this.runIdInput?`\xB7 ${this.runIdInput}`:""}</span>
        <input
          class="run-input"
          aria-label="Run ID"
          placeholder="supplier-risk-audit"
          .value=${this.runIdInput}
          @input=${a=>{this.runIdInput=a.target.value}}
        />
        <button
          type="button"
          class="primary"
          @click=${()=>void(this.runIdInput.trim()?this.loadRun(this.runIdInput):this.discoverRuns())}
        >
          Refresh
        </button>
        <button
          type="button"
          data-subtab="detail"
          aria-pressed=${this.subTab==="detail"?"true":"false"}
          @click=${()=>{this.subTab="detail"}}
        >
          Detail & Transcript
        </button>
        <button
          type="button"
          data-subtab="thread"
          aria-pressed=${this.subTab==="thread"?"true":"false"}
          @click=${()=>{this.subTab="thread";let a=this.runIdInput.trim();a&&a!==this.runView?.runId&&!this.loading&&this.loadRun(a)}}
        >
          Thread Graph
        </button>
      </header>
      <section class="runner-bar" aria-label="Runner status bar">
        <span class=${`badge ${i?"ok":"warn"}`}>
          ${i?`${s.onlineCount} runner${s.onlineCount===1?"":"s"} online (${s.liveRuns}/${s.maxConcurrent||"\u221E"} active)`:"No runner online"}
        </span>
        ${s.onlineRunners.map(a=>o`<span class="muted">${a.runner_id}</span>`)}
        ${s.harnesses.map(a=>o`<span class="badge accent">${a.name}</span>`)}
        <span class="spacer"></span>
        ${i?c:o`<button
              type="button"
              data-action="start-runner"
              @click=${()=>this.dispatchEvent(new CustomEvent("escurel-start-runner",{bubbles:!0,composed:!0}))}
            >
              Start Local Runner
            </button>`}
        <button
          type="button"
          class="primary"
          data-action="trigger-run"
          @click=${()=>{this.triggerOpen=!0}}
        >
          + Trigger Run
        </button>
        <button
          type="button"
          data-action="pause-runner"
          ?disabled=${this.runnerActionPending}
          @click=${()=>void this.runTenantControl("pause")}
        >
          Pause Runner
        </button>
        <button
          type="button"
          data-action="resume-runner"
          ?disabled=${this.runnerActionPending}
          @click=${()=>void this.runTenantControl("resume")}
        >
          Resume Runner
        </button>
      </section>
      ${this.recentRuns.length?o`<nav class="recent-runs" aria-label="Recent runs">
            <span class="recent-label">Recent:</span>
            ${this.recentRuns.map(a=>o`<button
                type="button"
                data-run-id=${a.runId}
                title=${a.runId}
                aria-pressed=${this.runIdInput===a.runId?"true":"false"}
                @click=${()=>void this.loadRun(a.runId)}
              >
                ${a.title} · ${a.shortId} (${a.status})
              </button>`)}
          </nav>`:c}
      <main class="runs-body">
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
        ${e?o`<div class="empty-state" role="status">
              No runs recorded yet. Trigger a skill or enter a run ID above.
            </div>`:this.subTab==="detail"?this.runView?o`<escurel-run-detail
                  .view=${this.runView}
                  .transcript=${this.transcript}
                  .steerReply=${this.steerReplyState}
                  @escurel-message=${a=>void this.handleRunMessage(a.detail)}
                ></escurel-run-detail>`:c:t?o`<escurel-thread-canvas
                  .view=${this.threadView}
                  .layout=${this.threadLayout}
                  .focus=${this.threadFocus}
                ></escurel-thread-canvas>`:o`<div class="empty-state" role="status">
                  No lineage graph available for this run yet.
                </div>`}
      </main>
      <escurel-trigger-dialog
        .open=${this.triggerOpen}
        .transport=${this.transport}
        .skill=${this.runView?.skill??this.skills[0]?.id??""}
        .skills=${this.skills}
        .runtimes=${this.runtimes}
        @escurel-close=${()=>{this.triggerOpen=!1}}
        @escurel-triggered=${a=>{this.controlBanner={tone:"ok",text:`Queued event ${a.detail.eventId}.`,...a.detail.runId?{newRunId:a.detail.runId}:{}}}}
      ></escurel-trigger-dialog>
    `}};u([f({attribute:!1})],I.prototype,"transport",2),u([f({type:String})],I.prototype,"initialRunId",2),u([h()],I.prototype,"recentRuns",2),u([h()],I.prototype,"runView",2),u([h()],I.prototype,"transcript",2),u([h()],I.prototype,"threadView",2),u([h()],I.prototype,"threadLayout",2),u([h()],I.prototype,"threadFocus",2),u([h()],I.prototype,"subTab",2),u([h()],I.prototype,"loading",2),u([h()],I.prototype,"discovered",2),u([h()],I.prototype,"error",2),u([h()],I.prototype,"runIdInput",2),u([h()],I.prototype,"rootEventId",2),u([h()],I.prototype,"runPageId",2),u([h()],I.prototype,"runtimes",2),u([h()],I.prototype,"skills",2),u([h()],I.prototype,"controlBanner",2),u([h()],I.prototype,"steerReplyState",2),u([h()],I.prototype,"triggerOpen",2),u([h()],I.prototype,"runnerActionPending",2);customElements.get("escurel-runs-panel")||customElements.define("escurel-runs-panel",I);function go(n){return n.map((r,e)=>{let t=r.metadata??{},s=typeof t.run_id=="string"?t.run_id:void 0;return r.role==="assistant"?{kind:"assistant",key:r.msg_id??`row-${e}`,text:r.content,ts:r.ts,status:"ok",...s?{runId:s}:{},drafts:[]}:{kind:"user",key:r.msg_id??`row-${e}`,text:r.content,ts:r.ts}})}var Z=class extends y{constructor(){super(...arguments);this.channel="#supply-chain";this.channels=["#supply-chain","#ops","#general"];this.messages=[];this.sending=!1;this.newChatCounter=1}static{this.styles=[_,k`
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
    `]}updated(e){(e.has("transport")||e.has("channel"))&&this.transport&&queueMicrotask(()=>void this.loadMessages())}async loadMessages(){if(this.transport?.listMessages){this.error=void 0;try{let e=await this.transport.listMessages({chat_group_id:this.channel,limit:100,direction:"asc"});this.messages=e.messages??[]}catch(e){this.error=e instanceof Error?e.message:String(e)}}}async sendMessage(e){let t=e.trim();if(!(!t||!this.transport?.appendMessage||this.sending)){this.sending=!0,this.error=void 0;try{await this.transport.appendMessage({chat_group_id:this.channel,role:"user",content:t}),await this.loadMessages()}catch(s){this.error=s instanceof Error?s.message:String(s)}finally{this.sending=!1}}}async handleChatMessage(e){if(!(!e||typeof e!="object"))switch(e.type){case"send":await this.sendMessage(e.text);return;case"open-conversation":this.channels.includes(e.key)&&(this.channel=e.key);return;case"new-chat":{let t=`#chat-${this.newChatCounter++}`;this.channels=[...this.channels,t],this.messages=[],this.channel=t;return}case"show-run":{let t=this.buildChatState().rows.find(s=>s.key===e.key);t?.kind==="assistant"&&t.runId&&this.dispatchEvent(new CustomEvent("escurel-open-run",{detail:{runId:t.runId},bubbles:!0,composed:!0}));return}case"open-wikilink":this.dispatchEvent(new CustomEvent("escurel-wikilink",{detail:e.wikilink,bubbles:!0,composed:!0}));return;case"review-draft":this.dispatchEvent(new CustomEvent("escurel-review-draft",{detail:{key:e.key,index:e.index},bubbles:!0,composed:!0}));return;default:return}}buildChatState(){return{status:"ready",recent:this.channels.map(e=>({key:e,title:e,when:""})),current:{key:this.channel,title:this.channel},rows:go(this.messages),focus:[],canSend:!this.sending}}render(){return o`
      ${this.error?o`<div class="error-box">${this.error}</div>`:c}
      <div class="chat-host">
        <escurel-chat
          .state=${this.buildChatState()}
          @escurel-message=${e=>void this.handleChatMessage(e.detail)}
        ></escurel-chat>
      </div>
    `}};u([f({attribute:!1})],Z.prototype,"transport",2),u([f({type:String})],Z.prototype,"channel",2),u([f({type:Array})],Z.prototype,"channels",2),u([h()],Z.prototype,"messages",2),u([h()],Z.prototype,"sending",2),u([h()],Z.prototype,"error",2);customElements.get("escurel-chat-panel")||customElements.define("escurel-chat-panel",Z);var C=class extends y{constructor(){super(...arguments);this.tab="inbox";this.inboxEvents=[];this.inboxHasMore=!1;this.logEvents=[];this.logLabelFilter="escurel:run";this.logHasMore=!1;this.runtimes=[];this.loading=!1;this.errorMessage="";this.statusMessage="";this.assignDrafts={};this.captureOpen=!1;this.captureSkill="";this.capturePageId="";this.captureTitle="";this.captureBody="";this.captureMode="run";this.captureHarness="";this.capturing=!1}static{this.styles=[_,k`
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
    `]}updated(e){e.has("transport")&&this.transport&&this.transport!==this.lastTransport&&(this.lastTransport=this.transport,queueMicrotask(()=>void this.refresh()))}async refresh(){if(this.transport){this.loading=!0,this.errorMessage="";try{let[e]=await Promise.all([this.transport.listRuntimes?this.transport.listRuntimes().catch(()=>({runtimes:[]})):Promise.resolve({runtimes:[]}),this.loadInbox(!1),this.tab==="log"?this.loadEventLog(!1):Promise.resolve()]);this.runtimes=e.runtimes??[]}catch(e){this.errorMessage=e instanceof Error?e.message:String(e)}finally{this.loading=!1}}}async loadInbox(e){if(!this.transport?.listInbox)return;let t=await this.transport.listInbox({include_diagnostics:!0,limit:50,...e&&this.inboxCursor?{cursor:this.inboxCursor}:{}});this.inboxEvents=e?[...this.inboxEvents,...t.events??[]]:t.events??[],this.diagnostics=e?t.diagnostics??this.diagnostics:t.diagnostics,this.inboxCursor=t.next_cursor,this.inboxHasMore=!!(t.has_more&&t.next_cursor)}async loadEventLog(e){if(!this.transport?.listEvents)return;let t=this.logLabelFilter.trim()||"escurel:run",s=await this.transport.listEvents({label_skill:t,newest_first:!0,include_system:!0,limit:50,...e&&this.logCursor?{cursor:this.logCursor}:{}});this.logEvents=e?[...this.logEvents,...s.events??[]]:s.events??[],this.logCursor=s.next_cursor,this.logHasMore=!!(s.has_more&&s.next_cursor)}async switchTab(e){if(this.tab=e,e==="log")try{await this.loadEventLog(!1)}catch(t){this.errorMessage=t instanceof Error?t.message:String(t)}}async assign(e){let t=(this.assignDrafts[e]??"").trim();if(!t){this.errorMessage="Enter a target instance_page_id before assigning.";return}if(!this.transport?.assignEvent){this.errorMessage="This transport does not support assign_event.";return}this.assigningId=e,this.errorMessage="";try{await this.transport.assignEvent(e,t),this.lastCaptured=void 0,this.statusMessage=`Assigned ${e} to ${t}.`,this.assignDrafts={...this.assignDrafts,[e]:""},await this.loadInbox(!1)}catch(s){this.errorMessage=s instanceof Error?s.message:String(s)}finally{this.assigningId=void 0}}async submitCapture(){if(!this.transport?.captureEvent){this.errorMessage="This transport does not support capture_event.";return}let e=this.captureSkill.trim();if(!e){this.errorMessage="A label_skill is required to capture an event.";return}this.capturing=!0,this.errorMessage="";try{let t=Ve({skill:e,...this.capturePageId.trim()?{pageId:this.capturePageId.trim()}:{},mode:this.captureMode,...this.captureHarness.trim()?{harness:this.captureHarness.trim()}:{},...this.captureTitle.trim()?{title:this.captureTitle.trim()}:{},...this.captureBody.trim()?{body:this.captureBody.trim()}:{}}),s=await this.transport.captureEvent(t);this.lastCaptured={eventId:s.event_id,...s.run_id?{runId:s.run_id}:{}},this.statusMessage=`Captured event ${s.event_id}.`,this.captureTitle="",this.captureBody="",await this.loadInbox(!1)}catch(t){this.errorMessage=t instanceof Error?t.message:String(t)}finally{this.capturing=!1}}emitOpenPage(e){this.dispatchEvent(new CustomEvent("escurel-open-page",{detail:{pageId:e},bubbles:!0,composed:!0}))}emitOpenRun(e){this.dispatchEvent(new CustomEvent("escurel-open-run",{detail:e,bubbles:!0,composed:!0}))}emitStartRunner(){this.dispatchEvent(new CustomEvent("escurel-start-runner",{bubbles:!0,composed:!0}))}diagTone(e){return e==="eligible"||e==="ready"||e==="processed"?"ok":e==="claimed"?"accent":e==="incomplete"||e==="unavailable"||e==="awaiting_assignment"||e==="queued"?"warn":e==="requirements_unmet"||e==="rejected"||e==="error"||e==="dead_letter"?"bad":"accent"}renderCaptureDrawer(){if(!this.captureOpen)return c;let e=G(this.runtimes);return o`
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
    `}renderEventCard(e,t){let s=t?this.diagnostics?.events?.[e.event_id]:void 0,i=this.assignDrafts[e.event_id]??"";return o`
      <article class="event-card" data-event-id=${e.event_id}>
        <div class="event-top">
          <span class="event-title">${e.title||e.event_id}</span>
          <span class="badge accent">${e.label_skill}</span>
          <span class=${`badge ${e.status==="processed"?"ok":"warn"}`}>${e.status}</span>
          ${s?o`<span class=${`badge ${this.diagTone(s.state)}`}>${s.state}</span>`:c}
        </div>
        <div class="event-meta">
          <span>${e.event_id}</span>
          ${e.source?o`<span>source: ${e.source}</span>`:c}
          ${e.at?o`<span>${be(e.at)}</span>`:c}
          ${e.instance_page_id?o`<span>target: ${e.instance_page_id}</span>`:o`<span>unassigned</span>`}
        </div>
        ${e.body?o`<p class="event-body">${e.body}</p>`:c}
        ${s?.reason?o`<div class="diag-line">Diagnostic: ${s.reason}</div>`:c}
        <div class="event-actions">
          ${e.instance_page_id?o`<button
                type="button"
                data-open-page=${e.instance_page_id}
                @click=${()=>this.emitOpenPage(e.instance_page_id)}
              >
                Open page
              </button>`:t?o`
                  <input
                    type="text"
                    class="assign-input"
                    placeholder="markdown/instances/<skill>/<slug>.md"
                    data-assign-input=${e.event_id}
                    .value=${i}
                    @input=${a=>{this.assignDrafts={...this.assignDrafts,[e.event_id]:a.target.value}}}
                  />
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
                Open run
              </button>`:c}
        </div>
      </article>
    `}render(){let e=G(this.runtimes),t=e.onlineCount>0;return o`
      <header class="panel-header">
        <span class="title">Inbox &amp; Events</span>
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
          ${this.captureOpen?"Close Drawer":"+ Capture Event"}
        </button>
        <button type="button" @click=${()=>void this.refresh()}>Refresh</button>
      </header>

      <nav class="tabs" role="tablist" aria-label="Inbox and Event Log tabs">
        <button
          type="button"
          role="tab"
          class="tab-btn"
          data-tab="inbox"
          aria-selected=${this.tab==="inbox"?"true":"false"}
          @click=${()=>void this.switchTab("inbox")}
        >
          Inbox (${this.inboxEvents.length})
        </button>
        <button
          type="button"
          role="tab"
          class="tab-btn"
          data-tab="log"
          aria-selected=${this.tab==="log"?"true":"false"}
          @click=${()=>void this.switchTab("log")}
        >
          Event Log
        </button>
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

        ${this.tab==="inbox"?this.inboxEvents.length?o`
                ${this.inboxEvents.map(s=>this.renderEventCard(s,!0))}
                ${this.inboxHasMore?o`<button type="button" @click=${()=>void this.loadInbox(!0)}>
                      Load more
                    </button>`:c}
              `:o`<div class="empty-state" role="status">
                ${this.loading?"Loading inbox\u2026":"Inbox is clear. Capture an event to trigger a run."}
              </div>`:o`
              <div class="filter-bar">
                <label for="log-label-filter">Filter by label_skill</label>
                <input
                  id="log-label-filter"
                  type="text"
                  name="log-label-filter"
                  placeholder="escurel:run"
                  .value=${this.logLabelFilter}
                  @input=${s=>{this.logLabelFilter=s.target.value}}
                />
                <button
                  type="button"
                  data-action="apply-log-filter"
                  @click=${()=>void this.loadEventLog(!1)}
                >
                  Apply
                </button>
              </div>
              ${this.logEvents.length?o`
                    ${this.logEvents.map(s=>this.renderEventCard(s,!1))}
                    ${this.logHasMore?o`<button type="button" @click=${()=>void this.loadEventLog(!0)}>
                          Load more
                        </button>`:c}
                  `:o`<div class="empty-state" role="status">
                    No events found for <code>${this.logLabelFilter||"escurel:run"}</code>.
                  </div>`}
            `}
      </main>
    `}};u([f({attribute:!1})],C.prototype,"transport",2),u([h()],C.prototype,"tab",2),u([h()],C.prototype,"inboxEvents",2),u([h()],C.prototype,"diagnostics",2),u([h()],C.prototype,"inboxCursor",2),u([h()],C.prototype,"inboxHasMore",2),u([h()],C.prototype,"logEvents",2),u([h()],C.prototype,"logLabelFilter",2),u([h()],C.prototype,"logCursor",2),u([h()],C.prototype,"logHasMore",2),u([h()],C.prototype,"runtimes",2),u([h()],C.prototype,"loading",2),u([h()],C.prototype,"errorMessage",2),u([h()],C.prototype,"statusMessage",2),u([h()],C.prototype,"assignDrafts",2),u([h()],C.prototype,"assigningId",2),u([h()],C.prototype,"captureOpen",2),u([h()],C.prototype,"captureSkill",2),u([h()],C.prototype,"capturePageId",2),u([h()],C.prototype,"captureTitle",2),u([h()],C.prototype,"captureBody",2),u([h()],C.prototype,"captureMode",2),u([h()],C.prototype,"captureHarness",2),u([h()],C.prototype,"capturing",2),u([h()],C.prototype,"lastCaptured",2);customElements.get("escurel-inbox-panel")||customElements.define("escurel-inbox-panel",C);function Vu(n){return new Q({workspace:n})}function qu(n,r){let e=document.createElement("escurel-knowledge-explorer");return r.initialPageId&&(e.initialPageId=r.initialPageId),e.transport=new Q({workspace:r.workspace}),n.replaceChildren(e),e}function Uu(n,r){let e=document.createElement("escurel-inspector-shell");return r.activeTab&&(e.activeTab=r.activeTab),r.initialQueryRef&&(e.initialQueryRef=r.initialQueryRef),r.defaultToolProfile&&(e.defaultToolProfile=r.defaultToolProfile),e.transport=new Q({workspace:r.workspace}),n.replaceChildren(e),e}function ju(n,r){let e=document.createElement("escurel-runs-panel");return r.initialRunId&&(e.initialRunId=r.initialRunId),e.transport=new Q({workspace:r.workspace}),n.replaceChildren(e),e}function Ku(n,r){let e=document.createElement("escurel-chat-panel");return r.channel&&(e.channel=r.channel),r.channels&&(e.channels=r.channels),e.transport=new Q({workspace:r.workspace}),n.replaceChildren(e),e}function Gu(n,r){let e=document.createElement("escurel-inbox-panel");return e.transport=new Q({workspace:r.workspace}),n.replaceChildren(e),e}export{$r as AGENT_SKILL_ID,jt as EscurelChat,Z as EscurelChatPanel,zt as EscurelDetails,C as EscurelInboxPanel,T as EscurelInspectorShell,R as EscurelKnowledgeExplorer,Me as EscurelOverview,se as EscurelPageAsUi,ut as EscurelReviewPreview,D as EscurelRunDetail,xe as EscurelRunTranscript,I as EscurelRunsPanel,Le as EscurelSkillPage,B as EscurelThreadCanvas,A as EscurelTriggerDialog,rs as KNOWLEDGE_EXTRA_TOOL_NAMES,ns as KNOWLEDGE_PROFILE_TOOL_NAMES,is as KNOWLEDGE_PROFILE_TOOL_SET,Bc as MAX_ZOOM,Oc as MIN_ZOOM,Oo as NIDOREL_LIGHT_CSS,xs as NIDOREL_LIGHT_TOKENS,Xt as PERSONAL_PROFILE_TOOL_NAMES,ss as PERSONAL_PROFILE_TOOL_SET,Rs as RUN_CONTROL_LABEL,Ts as RUN_CONTROL_RESULT_LABEL,Q as TauriTransport,wr as buildApprovalEvent,Rr as buildListInstancesArgs,Ve as buildManualTriggerEvent,Ss as buildRunControlEvent,Bn as clampZoom,eo as collectRecentRuns,Vu as createTauriTransport,St as deriveCapabilities,mr as fieldRows,Oe as filterToolsByProfile,Dn as fitToBounds,Ku as mountEscurelChat,qu as mountEscurelExplorer,Gu as mountEscurelInbox,Uu as mountEscurelInspector,ju as mountEscurelRuns,Sr as normalizeNeighbours,Ct as normalizeToolDescriptors,zn as panToReveal,On as personIcon,Cr as resolveCapabilities,qe as sendRunControlViaTransport,We as splitButton,G as summarizeOnlineRuntimes,_ as theme,Tr as toServerNeighbourDirection,Fn as typeIcon,_r as unwrapMcpToolResult,Vt as zoomAboutPoint};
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
