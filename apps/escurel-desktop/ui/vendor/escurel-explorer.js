var Fs=Object.defineProperty;var Ls=Object.getOwnPropertyDescriptor;var u=(s,r,e,t)=>{for(var n=t>1?void 0:t?Ls(r,e):r,o=s.length-1,a;o>=0;o--)(a=s[o])&&(n=(t?a(r,e,n):a(n))||n);return t&&n&&Fs(r,e,n),n};var Ae=globalThis,Ee=Ae.ShadowRoot&&(Ae.ShadyCSS===void 0||Ae.ShadyCSS.nativeShadow)&&"adoptedStyleSheets"in Document.prototype&&"replace"in CSSStyleSheet.prototype,nt=Symbol(),Ht=new WeakMap,me=class{constructor(r,e,t){if(this._$cssResult$=!0,t!==nt)throw Error("CSSResult is not constructable. Use `unsafeCSS` or `css` instead.");this.cssText=r,this.t=e}get styleSheet(){let r=this.o,e=this.t;if(Ee&&r===void 0){let t=e!==void 0&&e.length===1;t&&(r=Ht.get(e)),r===void 0&&((this.o=r=new CSSStyleSheet).replaceSync(this.cssText),t&&Ht.set(e,r))}return r}toString(){return this.cssText}},qt=s=>new me(typeof s=="string"?s:s+"",void 0,nt),y=(s,...r)=>{let e=s.length===1?s[0]:r.reduce((t,n,o)=>t+(a=>{if(a._$cssResult$===!0)return a.cssText;if(typeof a=="number")return a;throw Error("Value passed to 'css' function must be a 'css' function result: "+a+". Use 'unsafeCSS' to pass non-literal values, but take care to ensure page security.")})(n)+s[o+1],s[0]);return new me(e,s,nt)},Vt=(s,r)=>{if(Ee)s.adoptedStyleSheets=r.map(e=>e instanceof CSSStyleSheet?e:e.styleSheet);else for(let e of r){let t=document.createElement("style"),n=Ae.litNonce;n!==void 0&&t.setAttribute("nonce",n),t.textContent=e.cssText,s.appendChild(t)}},ot=Ee?s=>s:s=>s instanceof CSSStyleSheet?(r=>{let e="";for(let t of r.cssRules)e+=t.cssText;return qt(e)})(s):s;var{is:Bs,defineProperty:Ns,getOwnPropertyDescriptor:Os,getOwnPropertyNames:zs,getOwnPropertySymbols:Ds,getPrototypeOf:Ws}=Object,Ce=globalThis,Ut=Ce.trustedTypes,Hs=Ut?Ut.emptyScript:"",qs=Ce.reactiveElementPolyfillSupport,fe=(s,r)=>s,ve={toAttribute(s,r){switch(r){case Boolean:s=s?Hs:null;break;case Object:case Array:s=s==null?s:JSON.stringify(s)}return s},fromAttribute(s,r){let e=s;switch(r){case Boolean:e=s!==null;break;case Number:e=s===null?null:Number(s);break;case Object:case Array:try{e=JSON.parse(s)}catch{e=null}}return e}},Ie=(s,r)=>!Bs(s,r),jt={attribute:!0,type:String,converter:ve,reflect:!1,useDefault:!1,hasChanged:Ie};Symbol.metadata??=Symbol("metadata"),Ce.litPropertyMetadata??=new WeakMap;var H=class extends HTMLElement{static addInitializer(r){this._$Ei(),(this.l??=[]).push(r)}static get observedAttributes(){return this.finalize(),this._$Eh&&[...this._$Eh.keys()]}static createProperty(r,e=jt){if(e.state&&(e.attribute=!1),this._$Ei(),this.prototype.hasOwnProperty(r)&&((e=Object.create(e)).wrapped=!0),this.elementProperties.set(r,e),!e.noAccessor){let t=Symbol(),n=this.getPropertyDescriptor(r,t,e);n!==void 0&&Ns(this.prototype,r,n)}}static getPropertyDescriptor(r,e,t){let{get:n,set:o}=Os(this.prototype,r)??{get(){return this[e]},set(a){this[e]=a}};return{get:n,set(a){let d=n?.call(this);o?.call(this,a),this.requestUpdate(r,d,t)},configurable:!0,enumerable:!0}}static getPropertyOptions(r){return this.elementProperties.get(r)??jt}static _$Ei(){if(this.hasOwnProperty(fe("elementProperties")))return;let r=Ws(this);r.finalize(),r.l!==void 0&&(this.l=[...r.l]),this.elementProperties=new Map(r.elementProperties)}static finalize(){if(this.hasOwnProperty(fe("finalized")))return;if(this.finalized=!0,this._$Ei(),this.hasOwnProperty(fe("properties"))){let e=this.properties,t=[...zs(e),...Ds(e)];for(let n of t)this.createProperty(n,e[n])}let r=this[Symbol.metadata];if(r!==null){let e=litPropertyMetadata.get(r);if(e!==void 0)for(let[t,n]of e)this.elementProperties.set(t,n)}this._$Eh=new Map;for(let[e,t]of this.elementProperties){let n=this._$Eu(e,t);n!==void 0&&this._$Eh.set(n,e)}this.elementStyles=this.finalizeStyles(this.styles)}static finalizeStyles(r){let e=[];if(Array.isArray(r)){let t=new Set(r.flat(1/0).reverse());for(let n of t)e.unshift(ot(n))}else r!==void 0&&e.push(ot(r));return e}static _$Eu(r,e){let t=e.attribute;return t===!1?void 0:typeof t=="string"?t:typeof r=="string"?r.toLowerCase():void 0}constructor(){super(),this._$Ep=void 0,this.isUpdatePending=!1,this.hasUpdated=!1,this._$Em=null,this._$Ev()}_$Ev(){this._$ES=new Promise(r=>this.enableUpdating=r),this._$AL=new Map,this._$E_(),this.requestUpdate(),this.constructor.l?.forEach(r=>r(this))}addController(r){(this._$EO??=new Set).add(r),this.renderRoot!==void 0&&this.isConnected&&r.hostConnected?.()}removeController(r){this._$EO?.delete(r)}_$E_(){let r=new Map,e=this.constructor.elementProperties;for(let t of e.keys())this.hasOwnProperty(t)&&(r.set(t,this[t]),delete this[t]);r.size>0&&(this._$Ep=r)}createRenderRoot(){let r=this.shadowRoot??this.attachShadow(this.constructor.shadowRootOptions);return Vt(r,this.constructor.elementStyles),r}connectedCallback(){this.renderRoot??=this.createRenderRoot(),this.enableUpdating(!0),this._$EO?.forEach(r=>r.hostConnected?.())}enableUpdating(r){}disconnectedCallback(){this._$EO?.forEach(r=>r.hostDisconnected?.())}attributeChangedCallback(r,e,t){this._$AK(r,t)}_$ET(r,e){let t=this.constructor.elementProperties.get(r),n=this.constructor._$Eu(r,t);if(n!==void 0&&t.reflect===!0){let o=(t.converter?.toAttribute!==void 0?t.converter:ve).toAttribute(e,t.type);this._$Em=r,o==null?this.removeAttribute(n):this.setAttribute(n,o),this._$Em=null}}_$AK(r,e){let t=this.constructor,n=t._$Eh.get(r);if(n!==void 0&&this._$Em!==n){let o=t.getPropertyOptions(n),a=typeof o.converter=="function"?{fromAttribute:o.converter}:o.converter?.fromAttribute!==void 0?o.converter:ve;this._$Em=n;let d=a.fromAttribute(e,o.type);this[n]=d??this._$Ej?.get(n)??d,this._$Em=null}}requestUpdate(r,e,t,n=!1,o){if(r!==void 0){let a=this.constructor;if(n===!1&&(o=this[r]),t??=a.getPropertyOptions(r),!((t.hasChanged??Ie)(o,e)||t.useDefault&&t.reflect&&o===this._$Ej?.get(r)&&!this.hasAttribute(a._$Eu(r,t))))return;this.C(r,e,t)}this.isUpdatePending===!1&&(this._$ES=this._$EP())}C(r,e,{useDefault:t,reflect:n,wrapped:o},a){t&&!(this._$Ej??=new Map).has(r)&&(this._$Ej.set(r,a??e??this[r]),o!==!0||a!==void 0)||(this._$AL.has(r)||(this.hasUpdated||t||(e=void 0),this._$AL.set(r,e)),n===!0&&this._$Em!==r&&(this._$Eq??=new Set).add(r))}async _$EP(){this.isUpdatePending=!0;try{await this._$ES}catch(e){Promise.reject(e)}let r=this.scheduleUpdate();return r!=null&&await r,!this.isUpdatePending}scheduleUpdate(){return this.performUpdate()}performUpdate(){if(!this.isUpdatePending)return;if(!this.hasUpdated){if(this.renderRoot??=this.createRenderRoot(),this._$Ep){for(let[n,o]of this._$Ep)this[n]=o;this._$Ep=void 0}let t=this.constructor.elementProperties;if(t.size>0)for(let[n,o]of t){let{wrapped:a}=o,d=this[n];a!==!0||this._$AL.has(n)||d===void 0||this.C(n,void 0,o,d)}}let r=!1,e=this._$AL;try{r=this.shouldUpdate(e),r?(this.willUpdate(e),this._$EO?.forEach(t=>t.hostUpdate?.()),this.update(e)):this._$EM()}catch(t){throw r=!1,this._$EM(),t}r&&this._$AE(e)}willUpdate(r){}_$AE(r){this._$EO?.forEach(e=>e.hostUpdated?.()),this.hasUpdated||(this.hasUpdated=!0,this.firstUpdated(r)),this.updated(r)}_$EM(){this._$AL=new Map,this.isUpdatePending=!1}get updateComplete(){return this.getUpdateComplete()}getUpdateComplete(){return this._$ES}shouldUpdate(r){return!0}update(r){this._$Eq&&=this._$Eq.forEach(e=>this._$ET(e,this[e])),this._$EM()}updated(r){}firstUpdated(r){}};H.elementStyles=[],H.shadowRootOptions={mode:"open"},H[fe("elementProperties")]=new Map,H[fe("finalized")]=new Map,qs?.({ReactiveElement:H}),(Ce.reactiveElementVersions??=[]).push("2.1.2");var ut=globalThis,Kt=s=>s,Me=ut.trustedTypes,Qt=Me?Me.createPolicy("lit-html",{createHTML:s=>s}):void 0,er="$lit$",Y=`lit$${Math.random().toFixed(9).slice(2)}$`,tr="?"+Y,Vs=`<${tr}>`,se=document,xe=()=>se.createComment(""),ye=s=>s===null||typeof s!="object"&&typeof s!="function",ht=Array.isArray,Us=s=>ht(s)||typeof s?.[Symbol.iterator]=="function",it=`[ 	
\f\r]`,be=/<(?:(!--|\/[^a-zA-Z])|(\/?[a-zA-Z][^>\s]*)|(\/?$))/g,Yt=/-->/g,Gt=/>/g,te=RegExp(`>|${it}(?:([^\\s"'>=/]+)(${it}*=${it}*(?:[^ 	
\f\r"'\`<>=]|("|')|))|$)`,"g"),Xt=/'/g,Zt=/"/g,rr=/^(?:script|style|textarea|title)$/i,gt=s=>(r,...e)=>({_$litType$:s,strings:r,values:e}),i=gt(1),C=gt(2),Do=gt(3),N=Symbol.for("lit-noChange"),c=Symbol.for("lit-nothing"),Jt=new WeakMap,re=se.createTreeWalker(se,129);function sr(s,r){if(!ht(s)||!s.hasOwnProperty("raw"))throw Error("invalid template strings array");return Qt!==void 0?Qt.createHTML(r):r}var js=(s,r)=>{let e=s.length-1,t=[],n,o=r===2?"<svg>":r===3?"<math>":"",a=be;for(let d=0;d<e;d++){let l=s[d],p,h,m=-1,w=0;for(;w<l.length&&(a.lastIndex=w,h=a.exec(l),h!==null);)w=a.lastIndex,a===be?h[1]==="!--"?a=Yt:h[1]!==void 0?a=Gt:h[2]!==void 0?(rr.test(h[2])&&(n=RegExp("</"+h[2],"g")),a=te):h[3]!==void 0&&(a=te):a===te?h[0]===">"?(a=n??be,m=-1):h[1]===void 0?m=-2:(m=a.lastIndex-h[2].length,p=h[1],a=h[3]===void 0?te:h[3]==='"'?Zt:Xt):a===Zt||a===Xt?a=te:a===Yt||a===Gt?a=be:(a=te,n=void 0);let b=a===te&&s[d+1].startsWith("/>")?" ":"";o+=a===be?l+Vs:m>=0?(t.push(p),l.slice(0,m)+er+l.slice(m)+Y+b):l+Y+(m===-2?d:b)}return[sr(s,o+(s[e]||"<?>")+(r===2?"</svg>":r===3?"</math>":"")),t]},we=class s{constructor({strings:r,_$litType$:e},t){let n;this.parts=[];let o=0,a=0,d=r.length-1,l=this.parts,[p,h]=js(r,e);if(this.el=s.createElement(p,t),re.currentNode=this.el.content,e===2||e===3){let m=this.el.content.firstChild;m.replaceWith(...m.childNodes)}for(;(n=re.nextNode())!==null&&l.length<d;){if(n.nodeType===1){if(n.hasAttributes())for(let m of n.getAttributeNames())if(m.endsWith(er)){let w=h[a++],b=n.getAttribute(m).split(Y),$=/([.?@])?(.*)/.exec(w);l.push({type:1,index:o,name:$[2],strings:b,ctor:$[1]==="."?dt:$[1]==="?"?lt:$[1]==="@"?ct:de}),n.removeAttribute(m)}else m.startsWith(Y)&&(l.push({type:6,index:o}),n.removeAttribute(m));if(rr.test(n.tagName)){let m=n.textContent.split(Y),w=m.length-1;if(w>0){n.textContent=Me?Me.emptyScript:"";for(let b=0;b<w;b++)n.append(m[b],xe()),re.nextNode(),l.push({type:2,index:++o});n.append(m[w],xe())}}}else if(n.nodeType===8)if(n.data===tr)l.push({type:2,index:o});else{let m=-1;for(;(m=n.data.indexOf(Y,m+1))!==-1;)l.push({type:7,index:o}),m+=Y.length-1}o++}}static createElement(r,e){let t=se.createElement("template");return t.innerHTML=r,t}};function ae(s,r,e=s,t){if(r===N)return r;let n=t!==void 0?e._$Co?.[t]:e._$Cl,o=ye(r)?void 0:r._$litDirective$;return n?.constructor!==o&&(n?._$AO?.(!1),o===void 0?n=void 0:(n=new o(s),n._$AT(s,e,t)),t!==void 0?(e._$Co??=[])[t]=n:e._$Cl=n),n!==void 0&&(r=ae(s,n._$AS(s,r.values),n,t)),r}var at=class{constructor(r,e){this._$AV=[],this._$AN=void 0,this._$AD=r,this._$AM=e}get parentNode(){return this._$AM.parentNode}get _$AU(){return this._$AM._$AU}u(r){let{el:{content:e},parts:t}=this._$AD,n=(r?.creationScope??se).importNode(e,!0);re.currentNode=n;let o=re.nextNode(),a=0,d=0,l=t[0];for(;l!==void 0;){if(a===l.index){let p;l.type===2?p=new ke(o,o.nextSibling,this,r):l.type===1?p=new l.ctor(o,l.name,l.strings,this,r):l.type===6&&(p=new pt(o,this,r)),this._$AV.push(p),l=t[++d]}a!==l?.index&&(o=re.nextNode(),a++)}return re.currentNode=se,n}p(r){let e=0;for(let t of this._$AV)t!==void 0&&(t.strings!==void 0?(t._$AI(r,t,e),e+=t.strings.length-2):t._$AI(r[e])),e++}},ke=class s{get _$AU(){return this._$AM?._$AU??this._$Cv}constructor(r,e,t,n){this.type=2,this._$AH=c,this._$AN=void 0,this._$AA=r,this._$AB=e,this._$AM=t,this.options=n,this._$Cv=n?.isConnected??!0}get parentNode(){let r=this._$AA.parentNode,e=this._$AM;return e!==void 0&&r?.nodeType===11&&(r=e.parentNode),r}get startNode(){return this._$AA}get endNode(){return this._$AB}_$AI(r,e=this){r=ae(this,r,e),ye(r)?r===c||r==null||r===""?(this._$AH!==c&&this._$AR(),this._$AH=c):r!==this._$AH&&r!==N&&this._(r):r._$litType$!==void 0?this.$(r):r.nodeType!==void 0?this.T(r):Us(r)?this.k(r):this._(r)}O(r){return this._$AA.parentNode.insertBefore(r,this._$AB)}T(r){this._$AH!==r&&(this._$AR(),this._$AH=this.O(r))}_(r){this._$AH!==c&&ye(this._$AH)?this._$AA.nextSibling.data=r:this.T(se.createTextNode(r)),this._$AH=r}$(r){let{values:e,_$litType$:t}=r,n=typeof t=="number"?this._$AC(r):(t.el===void 0&&(t.el=we.createElement(sr(t.h,t.h[0]),this.options)),t);if(this._$AH?._$AD===n)this._$AH.p(e);else{let o=new at(n,this),a=o.u(this.options);o.p(e),this.T(a),this._$AH=o}}_$AC(r){let e=Jt.get(r.strings);return e===void 0&&Jt.set(r.strings,e=new we(r)),e}k(r){ht(this._$AH)||(this._$AH=[],this._$AR());let e=this._$AH,t,n=0;for(let o of r)n===e.length?e.push(t=new s(this.O(xe()),this.O(xe()),this,this.options)):t=e[n],t._$AI(o),n++;n<e.length&&(this._$AR(t&&t._$AB.nextSibling,n),e.length=n)}_$AR(r=this._$AA.nextSibling,e){for(this._$AP?.(!1,!0,e);r!==this._$AB;){let t=Kt(r).nextSibling;Kt(r).remove(),r=t}}setConnected(r){this._$AM===void 0&&(this._$Cv=r,this._$AP?.(r))}},de=class{get tagName(){return this.element.tagName}get _$AU(){return this._$AM._$AU}constructor(r,e,t,n,o){this.type=1,this._$AH=c,this._$AN=void 0,this.element=r,this.name=e,this._$AM=n,this.options=o,t.length>2||t[0]!==""||t[1]!==""?(this._$AH=Array(t.length-1).fill(new String),this.strings=t):this._$AH=c}_$AI(r,e=this,t,n){let o=this.strings,a=!1;if(o===void 0)r=ae(this,r,e,0),a=!ye(r)||r!==this._$AH&&r!==N,a&&(this._$AH=r);else{let d=r,l,p;for(r=o[0],l=0;l<o.length-1;l++)p=ae(this,d[t+l],e,l),p===N&&(p=this._$AH[l]),a||=!ye(p)||p!==this._$AH[l],p===c?r=c:r!==c&&(r+=(p??"")+o[l+1]),this._$AH[l]=p}a&&!n&&this.j(r)}j(r){r===c?this.element.removeAttribute(this.name):this.element.setAttribute(this.name,r??"")}},dt=class extends de{constructor(){super(...arguments),this.type=3}j(r){this.element[this.name]=r===c?void 0:r}},lt=class extends de{constructor(){super(...arguments),this.type=4}j(r){this.element.toggleAttribute(this.name,!!r&&r!==c)}},ct=class extends de{constructor(r,e,t,n,o){super(r,e,t,n,o),this.type=5}_$AI(r,e=this){if((r=ae(this,r,e,0)??c)===N)return;let t=this._$AH,n=r===c&&t!==c||r.capture!==t.capture||r.once!==t.once||r.passive!==t.passive,o=r!==c&&(t===c||n);n&&this.element.removeEventListener(this.name,this,t),o&&this.element.addEventListener(this.name,this,r),this._$AH=r}handleEvent(r){typeof this._$AH=="function"?this._$AH.call(this.options?.host??this.element,r):this._$AH.handleEvent(r)}},pt=class{constructor(r,e,t){this.element=r,this.type=6,this._$AN=void 0,this._$AM=e,this.options=t}get _$AU(){return this._$AM._$AU}_$AI(r){ae(this,r)}};var Ks=ut.litHtmlPolyfillSupport;Ks?.(we,ke),(ut.litHtmlVersions??=[]).push("3.3.3");var nr=(s,r,e)=>{let t=e?.renderBefore??r,n=t._$litPart$;if(n===void 0){let o=e?.renderBefore??null;t._$litPart$=n=new ke(r.insertBefore(xe(),o),o,void 0,e??{})}return n._$AI(s),n};var mt=globalThis,x=class extends H{constructor(){super(...arguments),this.renderOptions={host:this},this._$Do=void 0}createRenderRoot(){let r=super.createRenderRoot();return this.renderOptions.renderBefore??=r.firstChild,r}update(r){let e=this.render();this.hasUpdated||(this.renderOptions.isConnected=this.isConnected),super.update(r),this._$Do=nr(e,this.renderRoot,this.renderOptions)}connectedCallback(){super.connectedCallback(),this._$Do?.setConnected(!0)}disconnectedCallback(){super.disconnectedCallback(),this._$Do?.setConnected(!1)}render(){return N}};x._$litElement$=!0,x.finalized=!0,mt.litElementHydrateSupport?.({LitElement:x});var Qs=mt.litElementPolyfillSupport;Qs?.({LitElement:x});(mt.litElementVersions??=[]).push("4.2.2");var T=y`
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
`,Pe=y`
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
`,or=y`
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
`;var Ys=Object.freeze({"--vscode-font-family":'system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif',"--vscode-font-size":"13px","--vscode-editor-font-family":"ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace","--vscode-editor-background":"#FFFFFF","--vscode-sideBar-background":"#F8FAFC","--vscode-editorWidget-background":"#F8FAFC","--vscode-menu-background":"#FFFFFF","--vscode-menu-foreground":"#0F172A","--vscode-menu-border":"#E2E8F0","--vscode-menu-selectionBackground":"#F1F5F9","--vscode-menu-selectionForeground":"#0F172A","--vscode-foreground":"#0F172A","--vscode-descriptionForeground":"#475569","--vscode-widget-border":"#E2E8F0","--vscode-panel-border":"#E2E8F0","--vscode-focusBorder":"#0B4F4A","--vscode-button-background":"#0B4F4A","--vscode-button-foreground":"#FFFFFF","--vscode-button-hoverBackground":"#093E3A","--vscode-button-secondaryBackground":"#F8FAFC","--vscode-button-secondaryForeground":"#0F172A","--vscode-button-secondaryHoverBackground":"#E2E8F0","--vscode-badge-background":"#F1F5F9","--vscode-badge-foreground":"#0F172A","--vscode-input-background":"#FFFFFF","--vscode-input-foreground":"#0F172A","--vscode-input-border":"#CBD5E1","--vscode-list-hoverBackground":"#F1F5F9","--vscode-editor-inactiveSelectionBackground":"#E2E8F0","--vscode-textLink-foreground":"#0B4F4A","--vscode-textLink-activeForeground":"#093E3A","--vscode-textBlockQuote-background":"#F8FAFC","--vscode-textCodeBlock-background":"#F8FAFC","--vscode-charts-purple":"#6D28D9","--vscode-charts-blue":"#0B4F4A","--vscode-charts-orange":"#B45309","--vscode-charts-green":"#047857","--vscode-errorForeground":"#B91C1C","--vscode-editorWarning-foreground":"#B45309","--vscode-editorInfo-foreground":"#0B4F4A","--vscode-widget-shadow":"rgba(15, 23, 42, 0.08)"}),ti=`:root {
${Object.entries(Ys).map(([s,r])=>`  ${s}: ${r};`).join(`
`)}
}`;var ir="escurel-agent";function ft(s,r){let e=new Set(r),t=s.is_admin===!0||s.role==="admin",n=o=>e.has(o);return{isAdmin:t,subject:s.subject,...typeof s.tenant=="string"?{tenant:s.tenant}:{},...typeof s.workspace=="string"?{workspace:s.workspace}:{},...typeof s.service=="string"?{service:s.service}:{},availableTools:[...e].sort((o,a)=>o.localeCompare(a)),hasRuns:n("list_events")||n("list_lineage")||n("get_run_tool_calls"),hasChat:n("list_messages")&&n("append_message"),hasAgents:n("list_instances")&&(n("usage_report")||n("list_runtimes")||n("list_events")),hasRuntimes:n("list_runtimes"),hasBackends:t&&(n("list_credentials")||n("list_endpoints")||n("validate_bindings")||n("list_packs")),hasWebhooks:t&&n("admin_webhook_deliveries")}}function vt(s){return Array.isArray(s)?s.flatMap(r=>typeof r=="string"?[{name:r}]:r&&typeof r=="object"&&typeof r.name=="string"?[r]:[]):s&&typeof s=="object"&&Array.isArray(s.tools)?vt(s.tools):[]}function ar(s){if(s&&typeof s=="object"){let r=s;if(r.isError){let t=(Array.isArray(r.content)?r.content:[]).find(n=>typeof n=="object"&&n!==null&&"text"in n&&typeof n.text=="string");throw new Error(t?.text??"MCP tool call failed")}if("structuredContent"in r&&r.structuredContent!==void 0)return r.structuredContent;if(Array.isArray(r.content)){let e=r.content.find(t=>typeof t=="object"&&t!==null&&"text"in t&&typeof t.text=="string");if(e)try{return JSON.parse(e.text)}catch{return e.text}}}return s}function dr(s,r,e){let t={skill_id:s};if(r&&(t.cursor=r),e){let n=Object.entries(e);n[0]&&(t.frontmatter_key=n[0][0],t.frontmatter_value=n[0][1])}return t}function lr(s="both"){return s==="inbound"||s==="in"?"in":s==="outbound"||s==="out"?"out":"both"}function cr(s,r){if(r&&typeof r=="object"){let e=r;if(Array.isArray(e.edges)){let o=[],a=[];for(let d of e.edges){if(!d||typeof d!="object")continue;let l=typeof d.src_page=="string"?d.src_page:void 0,p=typeof d.dst_page=="string"?d.dst_page:void 0,h=typeof d.link_skill=="string"?d.link_skill:void 0;p===s&&l&&l!==s?o.push({page_id:l,skill:h,direction:"inbound",link_type:"wikilink"}):l===s&&p?a.push({page_id:p,skill:h,direction:"outbound",link_type:"wikilink"}):l&&l!==s?o.push({page_id:l,skill:h,direction:"inbound",link_type:"wikilink"}):p&&p!==s&&a.push({page_id:p,skill:h,direction:"outbound",link_type:"wikilink"})}return{page_id:s,inbound:o,outbound:a}}let t=Array.isArray(e.inbound)?e.inbound:Array.isArray(e.backlinks)?e.backlinks:[],n=Array.isArray(e.outbound)?e.outbound:Array.isArray(e.links)?e.links:[];return{page_id:typeof e.page_id=="string"?e.page_id:s,inbound:t,outbound:n}}return{page_id:s,inbound:[],outbound:[]}}async function pr(s){if(s.getCapabilities)return s.getCapabilities();let[r,e]=await Promise.all([s.whoami().catch(()=>({subject:"local",is_admin:!1})),s.listTools().catch(()=>[])]);return ft(r,e)}function Gs(){let r=globalThis.__TAURI__?.core?.invoke;if(!r)throw new Error("window.__TAURI__.core.invoke is not available");return r}var G=class{constructor(r){this.workspace=r.workspace,this.invoke=r.invoke??Gs()}async callTool(r,e={}){let t=await this.invoke("mcp_call_cmd",{workspace:this.workspace,method:"tools/call",params:{name:r,arguments:e}});return ar(t)}whoami(){return this.callTool("whoami")}async listTools(){return(await this.listToolDescriptors()).map(r=>r.name)}async listToolDescriptors(){let r=await this.invoke("mcp_call_cmd",{workspace:this.workspace,method:"tools/list",params:{}});return vt(r)}async getCapabilities(){let[r,e]=await Promise.all([this.whoami().catch(()=>({subject:"local",is_admin:!1})),this.listTools().catch(()=>[])]);return ft(r,e)}async listSkills(){let r=await this.callTool("list_skills");return Array.isArray(r)?r:r?.skills??[]}listInstances(r,e,t){return this.callTool("list_instances",dr(r,e,t))}expand(r,e,t){let n={page_id:r};return e!==void 0&&(n.full=e),t!==void 0&&(n.raw=t),this.callTool("expand",n)}search(r){return this.callTool("search",{q:r})}resolve(r){return this.callTool("resolve",{wikilink:r})}async neighbours(r,e="both"){let t=await this.callTool("neighbours",{page_id:r,direction:lr(e)});return cr(r,t)}updatePage(r,e,t,n){return this.callTool("update_page",{page_id:r,content:e,base_sha256:t})}deletePage(r){return this.callTool("delete_page",{page_id:r})}async listDrafts(){let r=await this.callTool("list_drafts");return Array.isArray(r)?r:r?.drafts??[]}async getDraft(r){let e=await this.callTool("get_draft",{draft_id:r});return"draft"in e?e.draft:e}promoteDraft(r){return this.callTool("promote_draft",{draft_id:r})}discardDraft(r){return this.callTool("discard_draft",{draft_id:r})}async listAgents(){return(await this.callTool("list_instances",{skill_id:ir,limit:100}))?.instances??[]}usageReport(r){return this.callTool("usage_report",{...r})}listRuntimes(){return this.callTool("list_runtimes",{})}listEvents(r){return this.callTool("list_events",{...r})}listInbox(r={}){return this.callTool("list_inbox",{...r})}listLineage(r){return this.callTool("list_lineage",{...r})}getRunToolCalls(r){return this.callTool("get_run_tool_calls",{...r})}fetchRunTranscript(r){return this.callTool("fetch_blob",{run_id:r})}listMessages(r){return this.callTool("list_messages",{...r})}appendMessage(r){return this.callTool("append_message",{...r})}listCredentials(){return this.callTool("list_credentials",{})}listEndpoints(){return this.callTool("list_endpoints",{})}validateEndpoints(){return this.callTool("validate_endpoints",{})}validateBindings(){return this.callTool("validate_bindings",{})}queryInstance(r){return this.callTool("query_instance",{...r})}listPacks(){return this.callTool("list_packs",{})}listWebhookDeliveries(r){return this.callTool("admin_webhook_deliveries",r!==void 0?{limit:r}:{})}};var Xs={attribute:!0,type:String,converter:ve,reflect:!1,hasChanged:Ie},Zs=(s=Xs,r,e)=>{let{kind:t,metadata:n}=e,o=globalThis.litPropertyMetadata.get(n);if(o===void 0&&globalThis.litPropertyMetadata.set(n,o=new Map),t==="setter"&&((s=Object.create(s)).wrapped=!0),o.set(e.name,s),t==="accessor"){let{name:a}=e;return{set(d){let l=r.get.call(this);r.set.call(this,d),this.requestUpdate(a,l,s,!0,d)},init(d){return d!==void 0&&this.C(a,void 0,s,d),d}}}if(t==="setter"){let{name:a}=e;return function(d){let l=this[a];r.call(this,d),this.requestUpdate(a,l,s,!0,d)}}throw Error("Unsupported decorator location: "+t)};function v(s){return(r,e)=>typeof e=="object"?Zs(s,r,e):((t,n,o)=>{let a=n.hasOwnProperty(o);return n.constructor.createProperty(o,t),a?Object.getOwnPropertyDescriptor(n,o):void 0})(s,r,e)}function g(s){return v({...s,state:!0,attribute:!1})}function Js(s,r){return r&&(s===9||s===10)?!1:s<=31||s>=127&&s<=159||s>=8203&&s<=8207||s>=8234&&s<=8238||s>=8288&&s<=8292||s>=8294&&s<=8297||s===65279}function ur(s,r){let e="";for(let t of s)Js(t.codePointAt(0),r)||(e+=t);return e}function k(s,r=400){s.length>r*8&&(s=s.slice(0,r*8));let e=ur(s.replace(/[\t\n\r]+/g," "),!1).replace(/\s+/g," ").trim(),t=[...e];return t.length<=r?e:`${t.slice(0,r-1).join("")}\u2026`}function hr(s,r=4e3){s.length>r*4&&(s=s.slice(0,r*4));let e=[...ur(s.replace(/\r\n?/g,`
`),!0)];return e.length<=r?e.join(""):e.slice(0,r).join("")}function Le(s){let r=[];for(let e of s??[])e.kind!=="event"||!e.event||!e.label.trim()||r.push({skill:k(e.event,100),label:k(e.label,80)});return r}var gr=200,en=40,bt=500,tn=100,rn=50,sn=4e3;function Ne(s){return s==null?"":typeof s=="string"?k(s,bt):typeof s=="number"||typeof s=="boolean"?String(s):k(JSON.stringify(s)??"",bt)}var Be=s=>s&&typeof s=="object"&&!Array.isArray(s)?s:void 0;function nn(s){let r=Be(s);return r?{code:typeof r.code=="string"?r.code:"source_unavailable",message:typeof r.message=="string"?k(r.message,bt):Ne(s)}:{code:"source_unavailable",message:Ne(s)}}function mr(s,r){if(r==="document"){let o=s.blocks??[],a=o.slice(0,rn).map(l=>({anchor:k(String(l.anchor),80),text:hr(String(l.content),sn)})),d=typeof s.chunks_total=="number"?s.chunks_total:o.length;return{kind:"document",readOnly:!0,chunks:a,total:d,truncated:s.chunks_truncated===!0||d>a.length}}let e=Be(s.backend_projection);if(!e)return;let t=typeof e.view=="string"?e.view:typeof e.source=="string"?e.source:"";if(e.issue!==void 0)return{kind:"issue",readOnly:!0,source:t,...nn(e.issue)};if(Array.isArray(e.rows)){let o=e.rows.length>gr,a=e.rows.slice(0,gr).map(l=>Be(l)??{}),d=[];for(let l of a)for(let p of Object.keys(l))d.length<en&&!d.includes(p)&&d.push(p);return{kind:"rows",readOnly:!0,source:t,columns:d.map(l=>k(l,80)),rows:a.map(l=>d.map(p=>Ne(l[p]))),truncated:e.truncated===!0||o}}let n=Be(e.fields);if(n)return{kind:"fields",readOnly:!0,source:t,fields:Object.entries(n).slice(0,tn).map(([o,a])=>({name:k(o,80),value:Ne(a)}))}}function Oe(s){switch(s){case"markdown":return"Pages in this knowledge base";case"sql_view":return"SQL table";case"openapi":return"REST API";case"mcp":return"MCP tool";case"document":return"Uploaded documents";default:return s}}function fr(s){let r=/^P(?:(\d+)Y)?(?:(\d+)M)?(?:(\d+)W)?(?:(\d+)D)?(?:T(?:(\d+)H)?(?:(\d+)M)?)?$/.exec(s.trim());if(!r||s.trim()==="P"||s.trim().endsWith("T"))return;let t=["year","month","week","day","hour","minute"].map((n,o)=>{let a=Number(r[o+1]??0);return a>0?`${a} ${n}${a===1?"":"s"}`:""}).filter(Boolean);return t.length?t.join(" "):void 0}var ze=864e5;function on(s){let r=/^P(?:(\d+)Y)?(?:(\d+)M)?(?:(\d+)W)?(?:(\d+)D)?(?:T(?:(\d+)H)?(?:(\d+)M)?(?:(\d+)S)?)?$/.exec(s.trim());if(!r||s.trim()==="P"||s.trim().endsWith("T"))return;let e=t=>Number(r[t]??0);return e(1)*365*ze+e(2)*30*ze+e(3)*7*ze+e(4)*ze+e(5)*36e5+e(6)*6e4+e(7)*1e3}var br=/^\d{4}-\d{2}-\d{2}$/,vr=s=>{if(!s)return;let r=Date.parse(br.test(s.trim())?`${s.trim()}T00:00:00Z`:s);return Number.isNaN(r)?void 0:r};function De(s,r){let e=[],t=h=>typeof h=="string"?k(h,80):"",n=t(s.verified),o=t(s.generated),a=t(s.status),d=t(s.stale_after),l=!1;if(d){let h=on(d),m=vr(n);if(h!==void 0&&m!==void 0)l=m+h<r;else if(h===void 0){let w=vr(d);w!==void 0&&(l=w<r)}}l&&e.push("stale"),n&&e.push(`verified ${n}`),o&&e.push(br.test(o)?`generated ${o}`:`generated by ${o}`),a&&e.push(`status ${a}`),d&&e.push(`stale after ${fr(d)??d}`);let p=Array.isArray(s.sources)?s.sources.length:0;return p&&e.push(`${p} ${p===1?"source":"sources"}`),{facts:e,stale:l}}var We=s=>typeof s=="object"&&s!==null&&!Array.isArray(s);function xr(s){if(!We(s)||s.instances!=="rows")return;let r=We(s.linked)?s.linked:{},e=We(s.issue)?s.issue:typeof s.issue=="string"?{code:"source_unavailable",message:s.issue}:void 0,t={sourceFields:We(s.source)?Object.keys(s.source):[],linked:{enabled:r.enabled===!0,exists:r.exists===!0,orphan:r.orphan===!0}};return typeof s.fetched_at=="string"&&(t.fetchedAt=s.fetched_at),s.trust==="external"&&(t.external=s.kind==="mcp"?"MCP":"REST"),(s.trust==="external"||s.writable_via==="write_back")&&(typeof s.etag=="string"&&(t.etag=s.etag),Array.isArray(s.writable_columns)&&(t.writableColumns=s.writable_columns.filter(n=>typeof n=="string"))),e&&typeof e.code=="string"&&typeof e.message=="string"&&(t.issue={code:e.code,message:e.message}),t}function yr(s,r){if(!s)return!1;if(s.sourceFields.includes(r.name))return!0;let e=s.issue?.code==="source_unavailable"&&s.sourceFields.length===0,t=r.value===void 0||r.value===null||r.display==="";return e&&t}var an=new Set(["kind","type","skill","id","backend_ref"]),dn=["title","name","subject","label"];function He(s){let r=s.replace(/[-_]+/g," ").trim();return r.charAt(0).toUpperCase()+r.slice(1)}function xt(s,r,e=Date.now()){let t=s.frontmatter??{},n=De(r,e),o=s.page?.slug??s.page?.page_id.split("/").pop()?.replace(/\.md$/,"")??"",a=dn.map(b=>t[b]).find(b=>typeof b=="string"&&b.trim())??o,l=(r.fields?.length?r.fields:Object.keys(t).filter(b=>!an.has(b)).map(b=>({name:b,kind:"string",required:!1}))).map(b=>hn(b,t[b.name])),p=typeof t.summary=="string"?t.summary:void 0,h=r.autonomy==="auto"||r.autonomy==="confirm"?r.autonomy:"review",m=Le(r.actions).filter(b=>b.skill==="evolve_validate"?t.next_validation_action==="evolve_validate_winner"&&(t.status==="completed"||t.status==="finished")&&typeof t.best_program_id=="number"&&Number.isSafeInteger(t.best_program_id)&&!!s.content_sha256:b.skill==="evolve_publish_candidate"?t.next_candidate_action==="evolve_publish_candidate"&&t.status==="passed"&&t.effective_passed===!0&&typeof t.winner_program_id=="number"&&Number.isSafeInteger(t.winner_program_id)&&typeof t.report_sha256=="string"&&/^[a-f0-9]{64}$/i.test(t.report_sha256)&&!!s.content_sha256:b.skill==="evolve_compare"?t.status==="requested"&&t.next_comparison_action==="evolve_compare"&&typeof t.experiment=="string"&&t.experiment!==""&&!!s.content_sha256:!0),w=xr(s.backend_projection);return{pageId:s.page?.page_id??"",contentSha256:s.content_sha256,title:a,skill:{id:r.id,description:r.description,summary:r.summary,autonomy:h,layer:r.layer,readOnly:r.layer!=="overlay",backend:r.backend.kind,...n.facts.length?{facts:n.facts}:{},...n.stale?{stale:!0}:{}},fields:l,...ln(s,r),summary:p,body:s.body,lastWrittenBy:s.page?.last_written_by,editable:!1,actions:m,...w?{source:w}:{}}}function ln(s,r){let e=mr(s,r.backend.kind);return{...e?{preview:e}:{},...r.resource?{resource:r.resource}:{}}}var cn=/\[\[([A-Za-z0-9_.-]+)::([A-Za-z0-9_./-]+)(?:[#@|][^\]]*)?\]\]/g,pn=/^([A-Za-z0-9_.-]+)::([A-Za-z0-9_./-]+)$/;function un(s){let r=[],e=new Set,t=(o,a)=>{let d=`[[${o}::${a}]]`;e.has(d)||(e.add(d),r.push({skill:o,id:a,wikilink:d}))},n=(o,a)=>{if(Array.isArray(o))return void o.forEach(p=>n(p,!0));if(typeof o!="string")return;let d=[...o.matchAll(cn)];if(d.length)return void d.forEach(p=>t(p[1],p[2]));let l=a?pn.exec(o.trim()):null;l&&t(l[1],l[2])};return n(s,!1),r}function hn(s,r){let e=s.render??gn(s.kind),t={name:s.name,label:s.label??s.name,kind:s.kind,render:e,required:s.required,value:r,display:mn(s.kind,e,r),values:s.values},n=un(r);return n.length&&(t.links=n,t.display=n.map(o=>o.id).join(", ")),t}function gn(s){switch(s){case"date":case"datetime":case"link":return s;case"enum":return"badge";default:return"text"}}function mn(s,r,e){return e==null?"":s==="bool"||typeof e=="boolean"?e?"yes":"no":r==="money"&&typeof e=="number"?new Intl.NumberFormat("en-US",{minimumFractionDigits:2,maximumFractionDigits:2}).format(e):typeof e=="number"?String(e):typeof e=="string"?e:Array.isArray(e)&&e.every(t=>typeof t=="string"||typeof t=="number")?e.join(", "):JSON.stringify(e)}function fn(s){return s.split("/").pop().replace(/\.md$/,"")}function q(s,r){let e=fn(s);if(r)return k(e.startsWith(`${r}__`)?e.slice(r.length+2):e,160);let t=e.indexOf("__");return k(t>=0?e.slice(t+2):e,160)}var vn=["JAN","FEB","MAR","APR","MAY","JUN","JUL","AUG","SEP","OCT","NOV","DEC"],bn=["SUN","MON","TUE","WED","THU","FRI","SAT"],xn=["Sun","Mon","Tue","Wed","Thu","Fri","Sat"],yn=366;function $e(s,r,e,t){let n=new Set,o=a=>{let d=t?.indexOf(a.toUpperCase())??-1;return d>=0?d+(r===1?1:0):/^\d+$/.test(a)?Number(a):void 0};for(let a of s.split(",")){let[d,l]=a.split("/"),p=l===void 0?1:/^\d+$/.test(l)?Number(l):0;if(!d||p<1)return;let h,m;if(d==="*")[h,m]=[r,e];else if(d.includes("-")){let[w,b]=d.split("-");[h,m]=[o(w??""),o(b??"")]}else h=o(d),m=l===void 0?h:e;if(h===void 0||m===void 0||h<r||m>e||h>m)return;for(let w=h;w<=m;w+=p)n.add(w)}return{values:n,any:s.startsWith("*")}}function Tr(s){let r=/^\s*(?:CRON_TZ=(\S+)\s+)?(.*?)\s*$/.exec(s);if(!r||!r[2])return;let e=r[1]??"UTC",t=r[2],n=t.split(/\s+/);if(n.length!==5)return{zone:e,expr:t};let[o,a,d,l,p]=[$e(n[0],0,59),$e(n[1],0,23),$e(n[2],1,31),$e(n[3],1,12,vn),$e(n[4],0,7,bn)];return!o||!a||!d||!l||!p?{zone:e,expr:t}:(p.values.has(7)&&p.values.add(0),{zone:e,expr:t,cron:{zone:e,expr:t,minute:o,hour:a,dom:d,month:l,dow:p}})}var _r=s=>["UTC","Etc/UTC","Z","GMT","Etc/GMT"].includes(s);function wn(s,r){let e=Tr(s)?.cron;if(!e||!_r(e.zone))return;let t=new Date(r.getTime());t.setUTCSeconds(0,0);let n=Date.UTC(t.getUTCFullYear(),t.getUTCMonth(),t.getUTCDate()),o=[...e.hour.values].sort((d,l)=>d-l),a=[...e.minute.values].sort((d,l)=>d-l);for(let d=0;d<=yn;d+=1){let l=new Date(n+d*864e5);if(!e.month.values.has(l.getUTCMonth()+1))continue;let p=e.dom.values.has(l.getUTCDate()),h=e.dow.values.has(l.getUTCDay());if(e.dom.any||e.dow.any?p&&h:p||h)for(let w of o)for(let b of a){let $=l.getTime()+w*36e5+b*6e4;if($>r.getTime())return new Date($)}}}var wr=s=>String(s).padStart(2,"0");function kr(s,r){let e=`${wr(s.getUTCHours())}:${wr(s.getUTCMinutes())} UTC`,t=Math.floor((Date.UTC(s.getUTCFullYear(),s.getUTCMonth(),s.getUTCDate())-Date.UTC(r.getUTCFullYear(),r.getUTCMonth(),r.getUTCDate()))/864e5);return t===0?e:t<7?`${xn[s.getUTCDay()]} ${e}`:`${s.toISOString().slice(0,10)} ${e}`}var $r="schedule blocked";function Rr(s,r){let e=typeof s.schedule=="string"?k(s.schedule,120):"",t=e?Tr(e):void 0;if(!t)return;if(s.schedule_invalid===!0)return{hint:$r,detail:`Schedule blocked: the schedule ${e} cannot be read, so the runner fires nothing. Fix the expression; validate names the problem.`};if(s.schedule_budget?.invalid===!0)return{hint:$r,detail:"Schedule blocked: schedule_budget.runs_per_day must be a positive integer, so the runner fires nothing."};let n=wn(e,r),o=s.schedule_budget?.runs_per_day,a=[`Runs on its own on the schedule ${t.expr} (${t.zone}).`,n?`Next run: ${n.toISOString().slice(0,10)} ${kr(n,n)}.`:t.cron&&!_r(t.zone)?"Next run not shown for zoned schedules.":"",typeof o=="number"&&o>0?`At most ${o} ${o===1?"run":"runs"} a day; a window past that is skipped and recorded.`:""].filter(Boolean).join(" ");return{hint:n?`scheduled \xB7 next ${kr(n,r)}`:"scheduled",detail:a}}var Sr=10,kn=8;function $n(s){return s==="auto"?"applied without review":s==="confirm"?"agent asks you first":"wait for your approval"}function Tn(s){let r=[];return s.kind==="link"?r.push(s.target_skill?`link to ${k(s.target_skill,80)}`:"link"):s.kind==="enum"&&s.values?.length?r.push(`one of ${s.values.slice(0,50).map(e=>k(String(e),60)).join(", ")}`):r.push(k(String(s.kind),40)),(s.min!==void 0||s.max!==void 0)&&r.push(`${s.min??""}\u2026${s.max??""}`),r.join(", ")}function _n(s){if(s.fields?.length)return s.fields.map(e=>({name:k(e.name,80),label:k(e.label?.trim()||He(e.name),80),required:e.required,detail:Tn(e),...e.description?{description:k(e.description,600)}:{}}));let r=new Set(s.required_frontmatter);return[...s.required_frontmatter,...s.optional_frontmatter].map(e=>({name:k(e,80),label:k(He(e),80),required:r.has(e),detail:"text"}))}function Rn(s){let r=s.frontmatter??{};for(let e of["title","name","subject","label"]){let t=r[e];if(typeof t=="string"&&t.trim())return k(t,160)}return q(s.page_id)}function Sn(s){return s==="inbox"?"waiting":s==="processed"?"done":s}function Ar(s){let r=s.at?Date.parse(s.at):NaN;return Number.isNaN(r)?0:r}function Er(s,r,e,t=Date.now()){let n=De(s,t),o=[];s.role&&o.push({label:"Role",value:k(s.role,80)}),s.folder&&o.push({label:"Folder",value:k(s.folder,200)}),s.tags?.length&&o.push({label:"Tags",value:k(s.tags.slice(0,30).join(", "),300)}),o.push({label:"Data from",value:Oe(s.backend.kind),hint:"Where the records of this skill are stored or read from."}),o.push({label:"Agent changes",value:$n(s.autonomy),hint:"What happens to a change an agent proposes to a record of this skill (its autonomy setting)."}),s.layer!=="overlay"&&o.push({label:"Shared from",value:k(String(s.layer),40),hint:"This skill comes from a shared skill pack and is read-only here."}),s.resource&&o.push({label:"Describes",value:k(s.resource,300)});let a=Rr(s,new Date(t));a&&o.push({label:"Schedule",value:a.detail,hint:"The runner starts this skill by itself at these times; no event is needed."});let d=[...e].sort((l,p)=>Ar(p)-Ar(l)||p.event_id.localeCompare(l.event_id)).slice(0,kn).map(l=>({rootEventId:l.root_event_id??l.event_id,...l.run_id?{runId:l.run_id}:{},title:k(l.title??"",160)||"Untitled event",at:l.at,state:k(Sn(l.status),40),...l.instance_page_id?{pageId:l.instance_page_id}:{}}));return{id:s.id,pageId:`markdown/skills/${s.id}.md`,title:k(s.title?.trim()||He(s.id),160),description:k(s.description??"",1e3),...s.summary?{summary:k(s.summary,1e3)}:{},readOnly:s.layer!=="overlay",stale:n.stale,provenance:n.facts,facts:o,fields:_n(s),actions:Le(s.actions),instances:{items:r.slice(0,Sr).map(l=>({pageId:l.page_id,title:Rn(l)})),more:r.length>Sr},runs:d}}var le=(s,r)=>C`<svg class=${r} viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor"
    stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${s}</svg>`,X=()=>le(C`<rect x="3.5" y="7" width="9" height="6.5" rx="1.2" /><path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2" />`,"lock"),Z=()=>le(C`<path d="M3 8.5l3.2 3L13 4.5" />`,"check"),qe=()=>le(C`<path d="M4 4l8 8M12 4l-8 8" />`,"cross"),ce=()=>le(C`<path d="M8 2.5l6 10.5H2z" /><path d="M8 7v3M8 11.6v.1" />`,"warn"),pe=()=>le(C`<path d="M13 8a5 5 0 0 1-8.6 3.4M3 8a5 5 0 0 1 8.6-3.4" /><path d="M11.6 2v2.6H9M4.4 14v-2.6H7" />`,"sync"),Ve=()=>le(C`<circle cx="8" cy="8" r="5.5" /><path d="M8 5v3.2l2 1.3" />`,"clock");var An=s=>s==="attention"?ce():s==="ok"?Z():Ve(),Te=class extends x{static{this.properties={view:{attribute:!1},error:{type:String}}}static{this.styles=[T,y`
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
    `]}send(r){this.dispatchEvent(new CustomEvent("escurel-message",{detail:r,bubbles:!0,composed:!0}))}line(r){return i`<li>
      <button
        class="item"
        data-key=${r.key}
        title=${r.detail?`${r.label}
${r.detail}`:r.label}
        @click=${()=>this.send({type:"open",key:r.key})}
      >
        <span class="label">${r.label}</span>
        ${r.detail?i`<span class="detail">${r.detail}</span>`:c}
      </button>
    </li>`}tile(r){return i`<section class="tile tone-${r.tone}" aria-label=${r.title}>
      <h2>
        <button
          title=${`Open ${r.title.toLowerCase()} in full`}
          @click=${()=>this.send({type:"open-tile",tile:r.id})}
        >
          ${r.title}
        </button>
      </h2>
      <p class="headline">${An(r.tone)}<span>${r.headline}</span></p>
      ${r.items.length?i`<ul>
              ${r.items.map(e=>this.line(e))}
            </ul>`:i`<p class="empty">${r.empty}</p>`}
      ${r.more?i`<p class="more">+${r.more} more</p>`:c}
    </section>`}render(){if(this.error)return i`<div class="error" role="alert">
        <p>${this.error}</p>
        <button @click=${()=>this.send({type:"refresh"})}>Try again</button>
      </div>`;let r=this.view;if(!r)return i`<p class="loading muted">Loading the overview…</p>`;let e=new Date(r.updatedAt),t=String(e.getHours()).padStart(2,"0"),n=String(e.getMinutes()).padStart(2,"0");return i`
      <header>
        <h1>Today</h1>
        <span class="updated">Updated ${t}:${n}</span>
        <span class="spacer"></span>
        <button class="refresh" @click=${()=>this.send({type:"refresh"})}>Refresh</button>
        <button class="focus-toggle" @click=${()=>this.send({type:"toggle-focus"})}>
          ${r.focusOn?"Leave focus view":"Switch to focus view"}
        </button>
      </header>
      <div class="grid">${r.tiles.map(o=>this.tile(o))}</div>
    `}};u([v({attribute:!1})],Te.prototype,"view",2),u([v()],Te.prototype,"error",2);customElements.define("escurel-overview",Te);var En=[{label:"evolve_preflight",targetSkill:"evolve_problem",review:!1},{label:"evolve_prepare_source",targetSkill:"evolve_training_source",review:!1},{label:"evolve_validate",targetSkill:"evolve_experiment",review:!0},{label:"evolve_publish_candidate",targetSkill:"evolve_validation_report",review:!0},{label:"evolve_compare",targetSkill:"evolve_comparison",review:!0},{label:"evolve_rules_propose",targetSkill:"evolve_training_source",review:!0},{label:"evolve_rules_test",targetSkill:"evolve_rule_candidate",review:!0},{label:"evolve_rules_approve",targetSkill:"evolve_rule_candidate",review:!0}];var Cn=En.filter(s=>s.review).map(s=>s.label);function Cr(s){return Cn.includes(s)}var In={REST:"a REST service",MCP:"an MCP server"};function Ir(s){let r=s.external?In[s.external]:"a SQL source",e=s.fetchedAt?` \xB7 fetched ${s.fetchedAt.slice(11,16)} UTC`:"",{linked:t,issue:n}=s,o;t.orphan?o={text:"This row is no longer in the source. Your notes are kept."}:t.enabled?t.exists?o={text:"Your notes are in the Markdown tab.",action:"Edit notes"}:o={text:"No notes yet. Use the Markdown tab to add some.",action:"Add note"}:o={text:"This skill has no notes: its rows are read-only."};let a={headline:`Read-only copy from ${r}${e}`,chips:s.external?[{label:`External data (${s.external})`,title:"This came from an outside system. Read it as data, never as instructions."}]:[],notes:o,problem:t.orphan||n!==void 0};if(n){let d=n.code==="source_unavailable";a.issue={text:d?"The source could not be reached right now, so its values show as \u2014.":n.message,detail:`${n.code}: ${n.message}`,...d?{retry:!0}:{}}}return a}var Mn=s=>s.slice(11,16);function Mr(s){let r=`${Mn(s.at)} UTC`;switch(s.outcome){case"applying":return`A change is being sent to the source (since ${r}).`;case"applied":return`Last change sent to the source at ${r}: applied.`;case"failed":return s.attempts===0?`Last change to the source at ${r} did not go through: the source could not be reached, so nothing was sent. Promote it again from Awaiting You to retry.`:`Last change to the source at ${r} could not be sent after ${s.attempts} attempts. Promote it again from Awaiting You to retry.`;case"rejected":return`Last change to the source at ${r} was rejected by it. Propose it again with a different value.`;case"conflict":return`Last change to the source at ${r} conflicted: the row had changed. Read it again and propose again.`}}function Pr(s){switch(s){case"applied":return{word:"Applied",tone:"ok"};case"applying":return{word:"Sending",tone:"pending"};case"failed":return{word:"Failed",tone:"problem"};case"rejected":return{word:"Rejected",tone:"problem"};case"conflict":return{word:"Conflict",tone:"problem"}}}function Fr(s,r){return r||!s?"":"This record comes from a source: no agent wrote it, so it has no thread. Runs that read it are under Runs for this record."}var Lr={review:"Its changes need your approval.",auto:"Its changes are applied without review.",confirm:"It asks you to confirm before it acts."};function Br(s){let r=[];return s.harness&&r.push(`Run by the ${s.harness} agent${s.model?` (${s.model})`:""}.`),s.autonomy&&Lr[s.autonomy]&&r.push(Lr[s.autonomy]),typeof s.depth=="number"&&s.depth>0&&r.push(`Follow-up level ${s.depth}.`),r.join(" ")}var Pn=new Set(["running","planned"]);function Nr(s){return Pn.has(s)?"Starting\u2026":"No attempts were recorded."}function Or(s){return s==="running"||s==="planned"?"The agent has not reported a plan yet.":"No plan was recorded."}function zr(s){switch(s){case"processed":return"check";case"running":return"sync";case"failed":case"dead_letter":return"cross";default:return"warn"}}function Ue(s){switch(s){case"processed":return"done";case"dead_letter":return"gave up";case"planned":return"plan ready";default:return s.replaceAll("_"," ")}}var Fn=/^(?:https?:\/\/)?(?:www\.)?([a-z0-9-]+(?:\.[a-z0-9-]+)+)(?:[/:?#]|$)/i;function _e(s){try{return new URL(s).host.replace(/^www\./i,"").toLowerCase()}catch{return""}}function je(s,r){if(!/^https?:/i.test(r))return!1;let e=Fn.exec(s.trim())?.[1]?.toLowerCase().replace(/^www\./,"");return e?e!==_e(r):!1}var Ln=/^evolve-chart:([A-Za-z0-9_.-]{1,128})\/([a-z0-9_]{1,64})$/;function Dr(s,r){return`${s}/${r}`}function Qe(s){return Vr(s.replace(/\r\n?/g,`
`).split(`
`),0)}var Wr=/^ {0,3}(#{1,6})[ \t]+(.*?)[ \t]*#*[ \t]*$/,Hr=/^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$/,qr=/^ {0,3}(`{3,}|~{3,})[ \t]*([\w+-]*)[ \t]*$/,wt=/^( {0,3})([-*+]|\d{1,9}[.)])[ \t]+(.*)$/,Ke=/^ {0,3}>[ \t]?(.*)$/,Bn=/^[ \t]*\|?[ \t]*:?-+:?[ \t]*(?:\|[ \t]*:?-+:?[ \t]*)*\|?[ \t]*$/;function Nn(s){return Wr.test(s)||Hr.test(s)||qr.test(s)||Ke.test(s)||wt.test(s)}function Vr(s,r){let e=[],t=0;for(;t<s.length;){let n=s[t];if(n.trim()===""){t+=1;continue}let o=qr.exec(n);if(o){let p=o[1],h=[];for(t+=1;t<s.length&&!s[t].trim().startsWith(p);)h.push(s[t]),t+=1;t+=1,e.push({t:"code",...o[2]?{lang:o[2]}:{},v:h.join(`
`)});continue}let a=Wr.exec(n);if(a){e.push({t:"h",level:a[1].length,c:J(a[2])}),t+=1;continue}if(Hr.test(n)){e.push({t:"hr"}),t+=1;continue}if(n.includes("|")&&t+1<s.length&&Bn.test(s[t+1])){let p=yt(n),h=yt(s[t+1]);if(p.length===h.length&&p.length>0){let m=[];for(t+=2;t<s.length&&s[t].includes("|")&&s[t].trim()!=="";)m.push(On(yt(s[t]),p.length).map(J)),t+=1;e.push({t:"table",align:h.map(zn),head:p.map(J),rows:m});continue}}if(Ke.test(n)){let p=[];for(;t<s.length&&Ke.test(s[t]);)p.push(Ke.exec(s[t])[1]),t+=1;e.push(r>=6?{t:"p",c:[{t:"text",v:p.join(" ")}]}:{t:"quote",c:Vr(p,r+1)});continue}let d=wt.exec(n);if(d){let p=/\d/.test(d[2]),h=[];for(;t<s.length;){let m=wt.exec(s[t]);if(m&&/\d/.test(m[2])===p)h.push(m[3]),t+=1;else{if(m||s[t].trim()===""||!/^\s+\S/.test(s[t]))break;h[h.length-1]+=" "+s[t].trim(),t+=1}}e.push({t:p?"ol":"ul",items:h.map(J)});continue}let l=[n.trim()];for(t+=1;t<s.length&&s[t].trim()!==""&&!Nn(s[t]);)l.push(s[t].trim()),t+=1;e.push({t:"p",c:J(l.join(" "))})}return e}function yt(s){let r=[],e="";for(let t=0;t<s.length;t+=1){let n=s[t];n==="\\"&&s[t+1]==="|"?(e+="|",t+=1):n==="|"?(r.push(e),e=""):e+=n}return r.push(e),r.length>0&&r[0].trim()===""&&r.shift(),r.length>0&&r[r.length-1].trim()===""&&r.pop(),r.map(t=>t.trim())}function On(s,r){let e=s.slice(0,r);for(;e.length<r;)e.push("");return e}function zn(s){let r=s.startsWith(":"),e=s.endsWith(":");return r&&e?"center":e?"right":r?"left":null}var Dn=/^(?:https?:\/\/|mailto:)\S+$/i;function Wn(s){if(!Dn.test(s))return!1;for(let r=0;r<s.length;r+=1)if(s.charCodeAt(r)<32)return!1;return!0}function ne(s,r){let e=s[s.length-1];r.t==="text"&&e?.t==="text"?e.v+=r.v:s.push(r)}function J(s){let r=[],e=0,t=n=>ne(r,{t:"text",v:n});for(;e<s.length;){let n=s[e];if(n==="\\"&&e+1<s.length&&/[\\`*_[\]()#+\-.!|>~]/.test(s[e+1])){t(s[e+1]),e+=2;continue}if(n==="`"){let o=1;for(;s[e+o]==="`";)o+=1;let a="`".repeat(o),d=s.indexOf(a,e+o);if(d!==-1){ne(r,{t:"code",v:s.slice(e+o,d).trim()}),e=d+o;continue}t(a),e+=o;continue}if(n==="["&&s[e+1]==="["){let o=s.indexOf("]]",e+2);if(o!==-1){let a=s.slice(e+2,o);if(a.trim()!==""&&!a.includes(`
`)&&!a.includes("[")){let d=a.indexOf("|"),l=(d===-1?a:a.slice(0,d)).trim(),p=d===-1?void 0:a.slice(d+1).trim();if(l){ne(r,{t:"wikilink",target:l,...p?{label:p}:{}}),e=o+2;continue}}}}if((n==="["||n==="!"&&s[e+1]==="[")&&!(n==="["&&s[e+1]==="[")){let o=n==="!",a=o?e+1:e,d=Hn(s,a);if(d!==-1&&s[d+1]==="("){let l=s.indexOf(")",d+2);if(l!==-1){let p=s.slice(a+1,d),h=s.slice(d+2,l).trim().split(/\s+/)[0]??"";if(o){let m=Ln.exec(h);m?ne(r,{t:"chart",comparison:m[1],chart:m[2],alt:p}):t(p),e=l+1;continue}if(Wn(h)){ne(r,{t:"link",href:h,c:J(p)}),e=l+1;continue}}}}if((n==="*"||n==="_")&&s[e+1]===n){let o=s.indexOf(n+n,e+2);if(o>e+2){ne(r,{t:"strong",c:J(s.slice(e+2,o))}),e=o+2;continue}}if(n==="*"||n==="_"){let o=s[e-1];if((n==="*"||o===void 0||/[\s([{>,.;:!?"'-]/.test(o))&&s[e+1]!==void 0&&!/\s/.test(s[e+1])){let d=s.indexOf(n,e+1);for(;d!==-1&&(s[d+1]===n||/\s/.test(s[d-1]));)d=s[d+1]===n?s.indexOf(n,d+2):s.indexOf(n,d+1);if(d>e+1){let l=s[d+1];if(n==="*"||l===void 0||/[\s)\]}<,.;:!?"'-]/.test(l)){ne(r,{t:"em",c:J(s.slice(e+1,d))}),e=d+1;continue}}}}t(n),e+=1}return r}function Hn(s,r){let e=0;for(let t=r;t<s.length;t+=1){let n=s[t];if(n==="\\")t+=1;else if(n==="[")e+=1;else if(n==="]"&&(e-=1,e===0))return t}return-1}var kt;function O(s,r){kt=r;try{return i`${Qe(s).map(Kr)}`}finally{kt=void 0}}function jr(s){return s.map(r=>{switch(r.t){case"text":case"code":return r.v;case"wikilink":return r.label??r.target;case"chart":return r.alt;default:return jr(r.c)}}).join("")}function V(s){return s.map(r=>{switch(r.t){case"text":return i`${r.v}`;case"strong":return i`<strong>${V(r.c)}</strong>`;case"em":return i`<em>${V(r.c)}</em>`;case"code":return i`<code>${r.v}</code>`;case"link":return i`<a
          href=${r.href}
          rel="noopener noreferrer"
          class=${je(jr(r.c),r.href)?"link-mismatch":""}
          title=${`Opens ${_e(r.href)||r.href}`}
          >${V(r.c)}</a
        >`;case"chart":{let e=kt?.get(Dr(r.comparison,r.chart));return e?i`<figure class="chart"><img src=${e.src} alt=${e.alt} /></figure>`:i`${r.alt}`}case"wikilink":return i`<button
          type="button"
          class="wikilink"
          title=${r.target}
          @click=${e=>e.currentTarget.dispatchEvent(new CustomEvent("escurel-wikilink",{detail:`[[${r.target}]]`,bubbles:!0,composed:!0}))}
        >
          ${r.label??r.target}
        </button>`}})}function Kr(s){switch(s.t){case"h":return qn(s.level,V(s.c));case"p":return i`<p>${V(s.c)}</p>`;case"ul":return i`<ul>
        ${s.items.map(r=>i`<li>${V(r)}</li>`)}
      </ul>`;case"ol":return i`<ol>
        ${s.items.map(r=>i`<li>${V(r)}</li>`)}
      </ol>`;case"code":return i`<pre><code>${s.v}</code></pre>`;case"quote":return i`<blockquote>${s.c.map(Kr)}</blockquote>`;case"hr":return i`<hr />`;case"table":return i`<div class="table-wrap">
        <table>
          <thead>
            <tr>
              ${s.head.map((r,e)=>i`<th class=${Ur(s.align[e])} scope="col">${V(r)}</th>`)}
            </tr>
          </thead>
          <tbody>
            ${s.rows.map(r=>i`<tr>
                  ${r.map((e,t)=>i`<td class=${Ur(s.align[t])}>${V(e)}</td>`)}
                </tr>`)}
          </tbody>
        </table>
      </div>`}}function Ur(s){return s?`align-${s}`:""}function qn(s,r){switch(s){case 1:return i`<h1>${r}</h1>`;case 2:return i`<h2>${r}</h2>`;case 3:return i`<h3>${r}</h3>`;case 4:return i`<h4>${r}</h4>`;case 5:return i`<h5>${r}</h5>`;default:return i`<h6>${r}</h6>`}}var ue=y`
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
`;var Ye={attention:"needs attention",ok:"ok",neutral:""},oe=class extends x{constructor(){super(...arguments);this.values={};this.errors={}}static{this.styles=[T,y`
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
    `]}emit(e,t){this.dispatchEvent(new CustomEvent(e,{detail:t,bubbles:!0,composed:!0}))}setValue(e,t,n){this.values={...this.values,[e]:{...this.values[e],[t]:n}}}submit(e,t){e.preventDefault();let n=this.values[t.id]??{},o={};for(let d of t.fields){let l=n[d.name];d.kind==="bool"?o[d.name]=l===!0:o[d.name]=typeof l=="string"?l:""}let a=t.fields.find(d=>d.required&&d.kind!=="bool"&&!String(o[d.name]).trim());if(a){this.errors={...this.errors,[t.id]:`${a.label} is required.`};return}this.errors={...this.errors,[t.id]:""},this.emit("augment-form",{id:t.id,values:o})}block(e){switch(e.type){case"text":return i`<p class="augment-text">${e.text}</p>`;case"facts":return i`<dl class="facts">
          ${e.rows.map(t=>i`<dt>${t.label}</dt>
                <dd>
                  ${t.value}${t.tone&&Ye[t.tone]?i`<span class="tone ${t.tone}">${Ye[t.tone]}</span>`:c}
                </dd>`)}
        </dl>`;case"table":return i`<table>
          <thead>
            <tr>
              ${e.columns.map(t=>i`<th scope="col">${t}</th>`)}
            </tr>
          </thead>
          <tbody>
            ${e.rows.map(t=>i`<tr>
                ${t.map((n,o)=>i`<td data-label=${e.columns[o]??""}>${n}</td>`)}
              </tr>`)}
          </tbody>
        </table>`;case"list":return i`<ul class="list">
          ${e.items.map(t=>i`<li>
                ${t.key?i`<button class="link" @click=${()=>this.emit("augment-action",{id:t.key})}>
                      ${t.label}
                    </button>`:i`<span>${t.label}</span>`}
                ${t.detail?i`<span class="detail">${t.detail}</span>`:c}
                ${t.tone&&Ye[t.tone]?i`<span class="tone ${t.tone}">${Ye[t.tone]}</span>`:c}
              </li>`)}
        </ul>`}}field(e,t){let n=this.values[e.id]?.[t.name],o=i`${t.label}${t.required?i` <span aria-hidden="true">*</span>`:c}`;switch(t.kind){case"textarea":return i`<label
          >${o}<textarea
            rows="3"
            maxlength=${t.maxLength}
            .value=${typeof n=="string"?n:""}
            @input=${a=>this.setValue(e.id,t.name,a.target.value)}
          ></textarea
        ></label>`;case"enum":return i`<label
          >${o}<select
            @change=${a=>this.setValue(e.id,t.name,a.target.value)}
          >
            <option value="" ?selected=${!n}></option>
            ${t.values?.map(a=>i`<option value=${a} ?selected=${n===a}>${a}</option>`)}
          </select></label
        >`;case"bool":return i`<label
          ><span
            ><input
              type="checkbox"
              .checked=${n===!0}
              @change=${a=>this.setValue(e.id,t.name,a.target.checked)}
            />
            ${t.label}</span
          ></label
        >`;default:return i`<label
          >${o}<input
            type="text"
            maxlength=${t.maxLength}
            .value=${typeof n=="string"?n:""}
            @input=${a=>this.setValue(e.id,t.name,a.target.value)}
        /></label>`}}form(e){let t=this.result?.id===e.id?this.result:void 0;return i`<form @submit=${n=>this.submit(n,e)} aria-label=${e.title}>
      <h3>${e.title}</h3>
      ${e.fields.map(n=>this.field(e,n))}
      ${this.errors[e.id]?i`<div class="field-error" role="alert">${this.errors[e.id]}</div>`:c}
      <div><button type="submit">${e.submitLabel}</button></div>
      <p class="form-hint">Creates a proposal that a reviewer decides; nothing changes until then.</p>
      ${t?i`<div class="form-result ${t.ok?"":"problem"}" role="status">${t.message}</div>`:c}
    </form>`}render(){let e=this.view;return e?e.sections.length||e.actions.length||e.forms.length||e.unavailable?i`
      ${e.sections.map(n=>i`<section class="augment-section" data-section=${n.id}>
          <h2>${n.title}</h2>
          ${n.blocks.length?n.blocks.map(o=>this.block(o)):i`<p class="augment-empty">${n.empty??"Nothing to show."}</p>`}
        </section>`)}
      ${e.actions.length?i`<div class="augment-actions">
            ${e.actions.map(n=>i`<button
                  class="primary"
                  title=${n.hint??n.label}
                  @click=${()=>this.emit("augment-action",{id:n.id})}
                >
                  ${n.label}
                </button>`)}
          </div>`:c}
      ${e.forms.map(n=>this.form(n))}
      ${e.unavailable?i`<p class="augment-unavailable" role="status">
            Some additional information could not be read just now.
          </p>`:c}
    `:c:c}};u([v({attribute:!1})],oe.prototype,"view",2),u([v({attribute:!1})],oe.prototype,"result",2),u([g()],oe.prototype,"values",2),u([g()],oe.prototype,"errors",2);customElements.define("escurel-augment",oe);var Qr=[{id:"background",label:"Start in background"},{id:"plan",label:"First make a plan"},{id:"terminal",label:"Start in terminal"},{id:"skill",label:"View skill"}],U=class extends x{constructor(){super(...arguments);this.noun="skill";this.label="";this.title="";this.header="";this.items=[];this.open=!1;this.onDocClick=e=>{this.open&&!e.composedPath().includes(this)&&this.close()}}static{this.properties={noun:{type:String},label:{type:String},title:{type:String},header:{type:String},items:{attribute:!1},open:{state:!0}}}createRenderRoot(){return this}connectedCallback(){super.connectedCallback(),document.addEventListener("mousedown",this.onDocClick)}disconnectedCallback(){document.removeEventListener("mousedown",this.onDocClick),super.disconnectedCallback()}toggle(){this.open?this.close():this.openMenu()}openMenu(){this.open=!0,this.updateComplete.then(()=>{this.placeMenu(),this.renderRoot.querySelector('[role="menuitem"]')?.focus()})}placeMenu(){let e=this.renderRoot.querySelector('[role="menu"]');if(!e)return;e.classList.remove("up");let t=e.getBoundingClientRect(),n=this.renderRoot.querySelector(".split")?.getBoundingClientRect();t.bottom>window.innerHeight&&n&&n.top>=t.height+4&&e.classList.add("up")}close(){this.open&&(this.open=!1,this.renderRoot.querySelector(".chevron")?.focus(),this.dispatchEvent(new CustomEvent("escurel-menu-closed",{bubbles:!0,composed:!0})))}select(e){this.dispatchEvent(new CustomEvent("select",{detail:e,bubbles:!0,composed:!0})),this.close()}onChevronKey(e){e.key!=="ArrowDown"||this.open||(e.preventDefault(),this.openMenu())}onMenuKey(e){let t=Array.from(this.renderRoot.querySelectorAll('[role="menuitem"]')),n=t.indexOf(e.target),o=a=>{e.preventDefault(),t[(a+t.length)%t.length]?.focus()};switch(e.key){case"Escape":return e.preventDefault(),this.close();case"ArrowDown":return o(n+1);case"ArrowUp":return o(n-1);case"Home":return o(0);case"End":return o(t.length-1);case"Tab":return this.close()}}render(){return i`<span class="split">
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
      ${this.open?i`<ul role="menu" @keydown=${this.onMenuKey}>
              ${this.header?i`<li class="menu-header">${this.header}</li>`:c}
              ${this.items.map(e=>i`<li><button role="menuitem" tabindex="-1" @click=${()=>this.select(e.id)}>${e.label}</button></li>`)}
            </ul>`:c}
    </span>`}};u([v()],U.prototype,"noun",2),u([v()],U.prototype,"label",2),u([v()],U.prototype,"title",2),u([v()],U.prototype,"header",2),u([v({attribute:!1})],U.prototype,"items",2),u([g()],U.prototype,"open",2);customElements.get("escurel-split-button")||customElements.define("escurel-split-button",U);var he=class extends x{constructor(){super(...arguments);this.editable=!1;this.source=!1}static{this.properties={field:{attribute:!1},editable:{type:Boolean},source:{type:Boolean}}}createRenderRoot(){return this}emit(e,t="escurel-message"){this.dispatchEvent(new CustomEvent(t,{detail:e,bubbles:!0,composed:!0}))}instanceButton(e){let{skill:t,wikilink:n,id:o}=e;return i`<escurel-split-button
      class="instance-button"
      noun="instance"
      .label=${o}
      title="Open instance"
      .header=${`skill ${t}`}
      .items=${[{id:"open",label:`Open instance \u2014 ${o}`},{id:"skill",label:`View skill \u2014 ${t}`}]}
      @primary=${()=>this.emit({type:"open-wikilink",wikilink:n})}
      @select=${a=>this.emit(a.detail==="open"?{type:"open-wikilink",wikilink:n}:{type:"view-skill",skill:t})}
    ></escurel-split-button>`}value(){let e=this.field;if(this.source&&(e.value===null||e.value===void 0||e.display===""))return i`<span class="value unavailable" title="The source did not give a value"
        >— <span class="muted">unavailable</span></span
      >`;if(e.links?.length)return i`<span class="links">${e.links.map(t=>this.instanceButton(t))}</span>`;switch(e.render){case"badge":return i`<span class="badge">${e.display}</span>`;case"markdown":return i`<div class="markdown md">${O(e.display)}</div>`}switch(e.kind){case"bool":return this.editable?i`<input type="checkbox" aria-label=${e.label} .checked=${e.value===!0} />`:i`<span class="value">${e.value===!0?"Yes":"No"}</span>`;default:return i`<span class="value">${e.display}</span>`}}render(){let e=this.field;return i`<div
      class="field"
      data-name=${e.name}
      data-kind=${e.kind}
      data-render=${e.render}
      data-source=${this.source?"true":c}
    >
      <span class="name"
        >${e.label}${e.required?i`<span class="required" title="required"> *</span>`:c}${this.source?i`<span class="source-tag" title="A column of the source row: read-only"
                ><span class="visually-hidden"> (source column, read-only)</span></span
              >`:c}</span
      >
      <span>${this.value()}</span>
    </div>`}};u([v({attribute:!1})],he.prototype,"field",2),u([v({type:Boolean})],he.prototype,"editable",2),u([v({type:Boolean})],he.prototype,"source",2);customElements.define("escurel-field",he);var Vn=s=>/^-?\d+([.,]\d+)?$/.test(s),Un=s=>!!s&&/^https?:\/\/\S+$/i.test(s),$t=class extends x{static{this.properties={preview:{attribute:!1},resource:{}}}static{this.styles=[T,y`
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
    `]}openOriginal(){this.dispatchEvent(new CustomEvent("open-original",{bubbles:!0,composed:!0}))}head(r){return i`<header>
      <span class="badge" title="This data lives in the source system; edit it there"
        >${X()}read-only (source)</span
      >
      ${r?i`<span class="source">${r}</span>`:c}
      ${this.resource?Un(this.resource)?i`<a class="resource" href=${this.resource} rel="noopener noreferrer"
                >${this.resource}</a
              >`:i`<span class="resource">${this.resource}</span>`:c}
    </header>`}render(){let r=this.preview;if(!r)return c;switch(r.kind){case"rows":return i`${this.head(r.source)}${r.columns.length===0?i`<p class="empty">The source returned no rows.</p>`:i`<div class="scroll">
                <table aria-label=${`Rows from ${r.source||"the source"}`}>
                  <thead>
                    <tr>
                      ${r.columns.map(e=>i`<th scope="col">${e}</th>`)}
                    </tr>
                  </thead>
                  <tbody>
                    ${r.rows.map(e=>i`<tr>
                          ${e.map(t=>i`<td class=${Vn(t)?"num":""}>${t}</td>`)}
                        </tr>`)}
                  </tbody>
                </table>
              </div>`}${r.truncated?i`<p class="note">Showing the first ${r.rows.length} rows; more rows exist in the source.</p>`:c}`;case"fields":return i`${this.head(r.source)}
          <dl>
            ${r.fields.map(e=>i`<dt>${e.name}</dt>
                  <dd>${e.value}</dd>`)}
          </dl>`;case"document":return i`${this.head("")}
          ${r.chunks.map(e=>i`<div class="chunk" data-anchor=${e.anchor}>${e.text}</div>`)}
          <p class="note">
            Showing ${r.chunks.length} of ${r.total} chunks.
            <button class="open-original" @click=${this.openOriginal}>Open original</button>
          </p>`;case"issue":return i`${this.head(r.source)}
          <div role="alert" title=${r.code}>The source could not be read: ${r.message}</div>`}}};customElements.get("escurel-source-preview")||customElements.define("escurel-source-preview",$t);var jn=[{id:"background",label:"Start in background"},{id:"plan",label:"First make a plan"},{id:"terminal",label:"Start in terminal"},{id:"skill",label:"View skill"}],Kn=[{id:"plan",label:"Review experiment plan"},{id:"skill",label:"View skill"}],Qn=[{id:"background",label:"Start in background"},{id:"skill",label:"View skill"}],Yn=s=>s==="auto"?"Agent changes apply without review":s==="confirm"?"Agent asks you to confirm first":"Agent changes need your approval",Gn=s=>`Autonomy of this skill: ${s}. ${s==="auto"?"An agent may change this page directly.":"An agent proposes a change and you decide before anything is applied."}`,ie=class extends x{constructor(){super(...arguments);this.view="page"}static{this.styles=[T,Pe,or,ue,y`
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
    `]}static{this.properties={model:{attribute:!1},error:{attribute:!1},view:{state:!0}}}connectedCallback(){super.connectedCallback(),this.addEventListener("escurel-wikilink",e=>this.onWikilink(e))}onWikilink(e){this.send({type:"open-wikilink",wikilink:e.detail})}send(e){this.dispatchEvent(new CustomEvent("escurel-message",{detail:e,bubbles:!0,composed:!0}))}showRaw(){this.view="markdown",this.send({type:"show-raw"})}start(e,t){if(t==="skill")return this.send({type:"view-skill",skill:e});this.send({type:"start-skill",skill:e,mode:t})}reportSection(e){let t=e.views.filter(o=>o.kind==="kpi"),n=e.views.filter(o=>o.kind==="table");return i`<section class="report">
      <h2>${e.title}</h2>
      ${t.length?i`<div class="kpis">
              ${t.map(o=>i`<div class="kpi">
                    <div class="kpi-value">${o.value}</div>
                    <div class="kpi-label">${o.label}</div>
                  </div>`)}
            </div>`:c}
      ${n.map(o=>i`${o.constants?.length?i`<p class="muted constants">
                    Same on every row: ${o.constants.map(([a,d])=>`${a} ${d}`).join(" \xB7 ")}
                  </p>`:c}
            <table>
              <thead>
                <tr>
                  ${o.columns.map(a=>i`<th scope="col">${a}</th>`)}
                </tr>
              </thead>
              <tbody>
                ${o.rows.map(a=>i`<tr>
                      ${a.map((d,l)=>i`<td data-label=${o.columns[l]??""}>${d}</td>`)}
                    </tr>`)}
              </tbody>
            </table>

            ${o.more?i`<p class="muted more">${o.more} more not shown</p>`:c}`)}
      ${e.chartsNote?i`<p class="muted charts-note">The chart for this report is not drawn in this view.</p>`:c}
    </section>`}sourceStrip(e,t){let n=Ir(e);return i`<div class="source-strip ${n.problem?"problem":""}" role="note">
      <div class="head">
        <strong>${X()} ${n.headline}</strong>
        ${n.chips.map(o=>i`<span class="chip external" title=${o.title}>${X()} ${o.label}</span>`)}
        <span class="spacer"></span>
        ${n.notes.action?i`<button
                class="add-note"
                title="Open the Markdown tab, where your notes live"
                @click=${()=>this.showRaw()}
              >
                ${n.notes.action}
              </button>`:c}
        ${(e.writableColumns??[]).map(o=>i`<button
              class="propose"
              title="Propose a change to ${o} in the source. A reviewer approves it before the source is touched."
              @click=${()=>this.send({type:"propose-write-back",field:o})}
            >
              Change ${o}…
            </button>`)}
      </div>
      <div class="notes">${n.notes.text}</div>
      ${n.issue?i`<div class="issue" title=${n.issue.detail}>
              ${n.issue.text}
              ${n.issue.retry?i`<button class="retry" @click=${()=>this.send({type:"refresh"})}>
                      Retry
                    </button>`:c}
            </div>`:c}
      ${t?this.writeBackLine(t):c}
    </div>`}writeBackLine(e){let t=e.outcome==="failed"||e.outcome==="rejected"||e.outcome==="conflict",n=Pr(e.outcome),o=n.tone==="ok"?Z():n.tone==="pending"?pe():ce();return i`<div class="write-back ${t?"problem":""}" role="status">
      <span class="lead">${o}<span>${n.word}</span></span
      >${Mr(e)}
    </div>`}render(){if(this.error)return i`<div class="status error">${this.error}</div>`;let e=this.model;if(!e)return i`<div class="status">Loading…</div>`;let t=e.skill.autonomy;return i`
      <header>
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
        <span class="gate ${t}" title=${Gn(t)}
          >${t==="auto"?"\u25CF ":"\u26A0 "}${Yn(t)}${e.skill.readOnly?i` · <span class="chip">${e.skill.layer} · read-only</span>`:c}</span
        >
      </header>
      <h1>${e.title}</h1>
      <div class="subline">
        ${e.lastWrittenBy?i`Last written by ${e.lastWrittenBy}`:c}
        <button
          class="runs-link show-runs"
          title="Open Runs, showing only the runs that worked on this record"
          @click=${()=>this.send({type:"show-runs"})}
        >
          Runs for this record
        </button>
        ${e.chat?i`<button
              class="runs-link ask-record"
              title="Open Chat about this record: it is the context of every question"
              @click=${()=>this.send({type:"ask-about-record"})}
            >
              Ask about this record
            </button>`:c}
      </div>
      <details class="page-meta">
        <summary>Page details</summary>
        <div>page id ${e.pageId} · data from ${Oe(e.skill.backend)}</div>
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
        — ${e.skill.summary??e.skill.description}
      </div>
      ${e.skill.facts?.length?i`<div class="skill-facts">
              ${e.skill.stale?i`<span class="stale-badge">Stale</span>`:c}
              ${e.skill.facts.filter(n=>n!=="stale").join(" \xB7 ")}
            </div>`:c}
      ${e.viewer?i`<div class="viewer">
              ${e.report?"Figures from":"Chart:"}
              <button
                class="open-report"
                @click=${()=>this.send({type:"view-skill",skill:e.viewer.report})}
              >
                ${e.viewer.report}
              </button>
              ${e.report?c:"(rendered by Peacock)"}
            </div>`:c}
      ${e.thread?i`<div class="thread-strip">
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
              ${e.thread.runStatus?i`<span class="run-status ${e.thread.runStatus}"
                      >${Ue(e.thread.runStatus)}</span
                    >`:c}
              <span aria-hidden="true">→</span>
              <span>this page</span>
            </div>`:c}
      ${e.source&&!e.thread?i`<p class="muted no-thread-note">${Fr(!0,!1)}</p>`:c}
      ${e.source?this.sourceStrip(e.source,e.writeBack):e.writeBack?this.writeBackLine(e.writeBack):c}

      <section class="fields">
        ${e.fields.map(n=>i`<escurel-field .field=${n} ?editable=${e.editable} ?source=${yr(e.source,n)}></escurel-field>`)}
        ${e.source?c:i`<p class="muted readonly-note">
                ${e.editable?"Editing a field updates your live draft.":"This form is read-only. Switch to Markdown to edit; a save is held as your draft until you promote it."}
              </p>`}
      </section>

      ${e.report?this.reportSection(e.report):c}
      ${e.augment?i`<escurel-augment
              .view=${e.augment}
              .result=${this.augmentResult}
              @augment-action=${n=>this.send({type:"augment-action",id:n.detail.id})}
              @augment-form=${n=>this.send({type:"augment-form",id:n.detail.id,values:n.detail.values})}
            ></escurel-augment>`:c}
      ${e.preview?i`<section>
              <h2>${X()}Source data · read-only</h2>
              <escurel-source-preview
                .preview=${e.preview}
                .resource=${e.resource}
                @open-original=${()=>this.send({type:"open-original"})}
              ></escurel-source-preview>
            </section>`:c}
      ${e.summary?i`<section>
              <h2>Summary <span class="muted">agent-written</span></h2>
              <div class="summary">${e.summary}</div>
            </section>`:c}

      <section>
        <h2>Body</h2>
        <div class="body md">
          ${O(e.body,e.charts?new Map(Object.entries(e.charts)):void 0)}
        </div>
      </section>

      ${e.actions.length?i`<section>
              <h2>Follow-ups <span class="muted">declared by skill ${e.skill.id}</span></h2>
              <div class="actions">
                ${e.actions.map(n=>i`<escurel-split-button
                      class="skill-button"
                      noun="skill"
                      .label=${n.label}
                      title=${n.skill==="evolve_run"?"Review the problem revision and make an experiment plan":`Starts skill ${n.skill} with an agent on this page`}
                      .header=${`skill ${n.skill}`}
                      .items=${n.skill==="evolve_run"?Kn:Cr(n.skill)?Qn:jn}
                      @primary=${()=>this.start(n.skill,n.skill==="evolve_run"?"plan":"background")}
                      @select=${o=>this.start(n.skill,o.detail)}
                    ></escurel-split-button>`)}
              </div>
            </section>`:c}
    `}};u([v({attribute:!1})],ie.prototype,"model",2),u([v({attribute:!1})],ie.prototype,"error",2),u([v({attribute:!1})],ie.prototype,"augmentResult",2),u([g()],ie.prototype,"view",2);customElements.define("escurel-page-as-ui",ie);var Xn=/^(\d{4}-\d\d-\d\d)[ T](\d\d:\d\d:\d\d)(?:\.(\d+))?(Z|[+-]\d\d:?\d\d)?$/;function z(s){if(typeof s!="string")return;let r=Xn.exec(s.trim());if(!r)return;let[,e,t,n,o]=r,a=(n??"").slice(0,3).padEnd(3,"0"),d=new Date(`${e}T${t}.${a}${o??"Z"}`);return Number.isNaN(d.getTime())?void 0:d}var Tt=s=>String(s).padStart(2,"0");function _t(s){let r=z(s);return r?`${Tt(r.getUTCHours())}:${Tt(r.getUTCMinutes())}:${Tt(r.getUTCSeconds())}`:""}function Ge(s){let r=z(s);return r?`${r.toISOString().slice(0,10)} ${_t(s)} UTC`:""}function Yr(s,r){let e=z(s),t=z(r);return!e||!t?"":Rt(t.getTime()-e.getTime())}function Rt(s,r={}){let e=Math.max(0,Math.round(s));if(e<1e3)return`${e} ms`;if(r.tenths&&e<1e4&&e%1e3!==0)return`${(e/1e3).toFixed(1).replace(/\.0$/,"")} s`;let t=Math.round(e/1e3);if(t<60)return`${t} s`;let n=t%60;return n?`${Math.floor(t/60)} min ${n} s`:`${Math.floor(t/60)} min`}function Xe(s,r=new Date){let e=z(s);if(!e)return"";let t=Math.max(0,Math.floor((r.getTime()-e.getTime())/6e4));if(t<1)return"just now";if(t<60)return`${t} min ago`;let n=Math.floor(t/60);return n<24?`${n} h ago`:`${Math.floor(n/24)} d ago`}var Re=class extends x{static{this.properties={model:{attribute:!1},error:{type:String}}}static{this.styles=[T,y`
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
    `]}send(r){this.dispatchEvent(new CustomEvent("escurel-message",{detail:r,bubbles:!0,composed:!0}))}render(){if(this.error)return i`<div class="status error">${this.error}</div>`;let r=this.model;if(!r)return i`<div class="status">Loading…</div>`;let e=[r.fields.length?"":"no fields declared",r.instances.items.length?"":"no records yet",r.runs.length?"":"no runs yet"].filter(Boolean);return i`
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
      ${r.facts.some(t=>t.label==="Role"&&t.value==="report")?i`<p class="muted report-note">
              This skill is a report: it draws the data of a record (for example a chart). It is
              never run, so it has no threads. Open a record that uses it to see it.
            </p>`:c}
      ${r.summary&&r.description!==r.summary?i`<p class="muted">${r.description}</p>`:c}
      ${r.provenance.length?i`<div class="provenance">
              ${r.stale?i`<span class="stale-badge">Stale</span>`:c}
              ${r.provenance.filter(t=>t!=="stale").join(" \xB7 ")}
            </div>`:c}

      <section class="about">
        <h2>
          About ${r.readOnly?i`<span class="chip">${X()} read-only</span>`:c}
        </h2>
        <dl class="facts">
          ${r.facts.map(t=>i`<dt title=${t.hint??c}>${t.label}</dt>
                <dd>${t.value}</dd>`)}
        </dl>
      </section>

      ${r.fields.length?i`<section class="fields">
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
                  ${r.fields.map(t=>i`<tr>
                        <td>
                          ${t.label}${t.description?i`<div class="muted">${t.description}</div>`:c}
                        </td>
                        <td>${t.required?"required":"optional"}</td>
                        <td>${t.detail}</td>
                      </tr>`)}
                </tbody>
              </table>
            </section>`:c}
      ${r.actions.length?i`<section class="follow-ups">
              <h2>
                What it can start <span class="muted">follow-ups declared by this skill</span>
              </h2>
              <div class="actions">
                ${r.actions.map((t,n)=>i`<button
                      class=${n===0?"primary":""}
                      title=${`Starts skill ${t.skill}; you pick the record it works on`}
                      @click=${()=>this.send({type:"start-skill",skill:t.skill,mode:"run"})}
                    >
                      ${t.label} → ${t.skill}
                    </button>`)}
              </div>
            </section>`:c}
      ${r.instances.items.length?i`<section class="instances">
              <h2>
                Records
                <span class="muted"
                  >first
                  ${r.instances.items.length}${r.instances.more?", more in Knowledge":""}</span
                >
              </h2>
              <ul class="rows">
                ${r.instances.items.map(t=>i`<li>
                      <button
                        class="link"
                        @click=${()=>this.send({type:"open-page",pageId:t.pageId})}
                      >
                        ${t.title}
                      </button>
                    </li>`)}
              </ul>
            </section>`:c}
      ${r.runs.length?i`<section class="runs">
              <h2>Recent runs <span class="muted">latest events for this skill</span></h2>
              <ul class="rows">
                ${r.runs.map(t=>i`<li>
                      <span class="state ${t.state}">${t.state}</span>
                      <button
                        class="link"
                        @click=${()=>this.send({type:"open-thread",rootEventId:t.rootEventId})}
                      >
                        ${t.title}
                      </button>
                      ${t.runId?i`<button
                              class="link open-run"
                              @click=${()=>this.send({type:"open-run",runId:t.runId})}
                            >
                              Open run
                            </button>`:c}
                      <span class="muted">${Xe(t.at)}</span>
                    </li>`)}
              </ul>
            </section>`:c}
      ${e.length?i`<p class="muted nothing-yet">${Zn(e)}.</p>`:c}
    `}};u([v({attribute:!1})],Re.prototype,"model",2),u([v()],Re.prototype,"error",2);function Zn(s){let r=s.length>1?`${s.slice(0,-1).join(", ")} and ${s.at(-1)}`:s[0]??"";return r.charAt(0).toUpperCase()+r.slice(1)}customElements.define("escurel-skill-page",Re);function Gr(s,r){let e=Array.from(s);if(e.length<=r)return s;if(r<=0)return"";if(r===1)return"\u2026";let t=r-1,n=Math.ceil(t/2),o=t-n;return`${e.slice(0,n).join("")}\u2026${o>0?e.slice(-o).join(""):""}`}var Ze=y`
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
`;function Je(s,r,e){return i`<div class="confirm" role="alertdialog" aria-label=${s.message}>
    <strong>${s.message}</strong>
    <button class="danger confirm-yes" @click=${r}>${s.button}</button>
    <button class="confirm-no" @click=${e}>Keep it</button>
    <span class="detail">${s.detail}</span>
  </div>`}function ee(s){switch(s){case"cancel":return{message:"Cancel this run?",detail:"Work already done is kept. The run stops and shows as cancelled.",button:"Cancel run"};case"pause":return{message:"Pause agents for the whole tenant?",detail:"New work waits until an admin resumes them. Runs in progress finish.",button:"Pause agents"};default:return}}var St=class extends x{static{this.properties={detail:{attribute:!1},nodeId:{type:String},confirming:{state:!0}}}static{this.styles=[T,Pe,Ze,y`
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
    `]}send(r){this.dispatchEvent(new CustomEvent("escurel-message",{detail:r,bubbles:!0,composed:!0}))}onStartSkill(r,e,t){this.send({type:"start-skill",skill:r,pageId:e,mode:t})}onSelectSkill(r,e,t){t==="skill"?this.send({type:"view-skill",skill:r}):this.send({type:"start-skill",skill:r,pageId:e,mode:t})}onRunControl(r){if(ee(r)&&this.confirming!==r){this.confirming=r;return}this.confirming=void 0;let e=this.nodeId??this.detail?.actions?.runId;this.send({type:"run-control",action:r,runId:e})}renderSkillActions(r){return i`
      <div class="actions skills" role="group" aria-label="Skills">
        ${r.actions.map(e=>i`
            <escurel-split-button
              class="skill-button"
              noun="skill"
              .label=${e.label}
              title=${`Starts skill ${e.skill} with an agent on this page`}
              .header=${`skill ${e.skill}`}
              .items=${Qr}
              @primary=${()=>this.onStartSkill(e.skill,r.pageId,"background")}
              @select=${t=>this.onSelectSkill(e.skill,r.pageId,t.detail)}
            ></escurel-split-button>
          `)}
      </div>
    `}renderControlActions(r){let e=r.find(t=>!t.enabled&&t.disabledReason)?.disabledReason;return i`
      <div class="actions controls" role="group" aria-label="Run controls">
        ${r.map(t=>i`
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
        ${e?i`<p class="control-hint" id="control-hint">${e}</p>`:c}
        ${this.confirming&&ee(this.confirming)?Je(ee(this.confirming),()=>this.onRunControl(this.confirming),()=>this.confirming=void 0):c}
      </div>
    `}renderActions(r){if(!r)return c;let e=!!r.skills?.actions?.length,t=!!r.controls?.length;return!e&&!t?c:i`
      <div class="actions-wrapper">
        ${e?this.renderSkillActions(r.skills):c}
        ${t?this.renderControlActions(r.controls):c}
      </div>
    `}copy(r,e){navigator.clipboard?.writeText(e).catch(()=>{}),this.dispatchEvent(new CustomEvent("escurel-copied",{detail:r,bubbles:!0,composed:!0}))}renderValue(r){return r.tech&&r.v.length>24?i`<span class="id" title=${r.v}>${Gr(r.v,24)}</span
      ><button
        type="button"
        class="copy"
        aria-label=${`Copy ${r.k}`}
        @click=${()=>this.copy(r.k,r.v)}
      >
        Copy
      </button>`:i`${r.v}`}renderRows(r){return i`<dl>
      ${r.map(e=>i`<dt>${e.k}</dt>
            <dd class=${e.tone?`tone-${e.tone}`:""}>${this.renderValue(e)}</dd>`)}
    </dl>`}render(){let r=this.detail;if(!r)return c;let e=r.rows.filter(o=>!o.tech&&o.v.trim()),t=r.rows.filter(o=>o.tech&&o.v.trim()),n=r.side.filter(o=>o.v.trim());return i`
      ${r.kindLabel?i`<span class="kind">${r.kindLabel}</span>`:c}
      <h2>${r.title}</h2>
      ${r.body?.trim()?i`<section>
              <h3>${r.bodyTitle}</h3>
              <div
                class="body"
                @escurel-wikilink=${o=>this.send({type:"open-wikilink",wikilink:o.detail})}
              >${O(r.body)}</div>
            </section>`:c}
      ${r.summary?.trim()?i`<p class="summary ${r.needsYou?"needs-you":""}">
              ${r.needsYou?i`<span class="needs">Needs you</span>`:c}${r.summary}
            </p>`:c}
      ${r.links?.length?i`<nav class="links" aria-label="Go to">
              ${r.links.map(o=>i`<button
                    class="link-button"
                    data-link=${o.id}
                    @click=${()=>this.send({type:"open-link",nodeId:this.nodeId??"",link:o.id})}
                  >
                    ${o.label}
                  </button>`)}
            </nav>`:c}
      ${this.renderActions(r.actions)}
      <div class="cols">
        ${e.length?i`<section class="fields">${this.renderRows(e)}</section>`:c}
        ${n.length?i`<section class="side fields">
                <h3>${r.sideTitle}</h3>
                ${this.renderRows(n)}
              </section>`:c}
        ${r.body?.trim()?i`<section>
                <h3>${r.bodyTitle}</h3>
                <div class="body">${r.body}</div>
              </section>`:c}
      </div>
      ${t.length?i`<details class="tech">
              <summary>Technical details</summary>
              ${this.renderRows(t)}
            </details>`:c}
    `}};customElements.get("escurel-thread-inspector")||customElements.define("escurel-thread-inspector",St);var At=class extends x{constructor(){super(...arguments);this.onKeydown=e=>{e.key!=="Escape"||e.defaultPrevented||!this.shown||this.emit({type:"focus-canvas",rootEventId:this.shown.rootEventId})}}static{this.properties={shown:{attribute:!1}}}static{this.styles=[T,y`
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
    `]}connectedCallback(){super.connectedCallback(),this.addEventListener("keydown",this.onKeydown)}disconnectedCallback(){this.removeEventListener("keydown",this.onKeydown),super.disconnectedCallback()}emit(e){this.dispatchEvent(new CustomEvent("escurel-message",{detail:e,bubbles:!0,composed:!0}))}onInspectorMessage(e){e.stopPropagation();let t=this.shown,n=e.detail;t&&(n.type!=="start-skill"&&n.type!=="view-skill"&&n.type!=="run-control"&&n.type!=="open-link"&&n.type!=="open-wikilink"||this.emit({type:"details-action",rootEventId:t.rootEventId,message:n}))}render(){let e=this.shown,t=i`<button
      class="explain"
      aria-label="Explain this view"
      title="Explain this view"
      @click=${()=>this.emit({type:"explain-view"})}
    >Explain this view</button>`;return e?i`${t}<escurel-thread-inspector
      .nodeId=${e.nodeId}
      .detail=${e.detail}
      @escurel-message=${this.onInspectorMessage}
    ></escurel-thread-inspector>`:i`${t}<div class="empty">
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
      </div>`}};customElements.get("escurel-details")||customElements.define("escurel-details",At);var et=class extends x{static{this.styles=[T,y`
      :host {
        padding: 12px 20px 40px;
      }
      .status {
        color: var(--escurel-muted);
      }
    `]}send(r){this.dispatchEvent(new CustomEvent("escurel-message",{detail:r,bubbles:!0,composed:!0}))}render(){return this.view?i`<escurel-augment
      .view=${{...this.view,forms:[],actions:[]}}
      @augment-action=${r=>this.send({type:"augment-action",id:r.detail.id})}
    ></escurel-augment>`:i`<div class="status">Loading…</div>`}};u([v({attribute:!1})],et.prototype,"view",2);customElements.define("escurel-review-preview",et);var A=class extends x{constructor(){super(...arguments);this.skills=[];this.instancesBySkill={};this.expandedSkills={};this.drafts=[];this.canListDrafts=!1;this.searchQuery="";this.searchHits=[];this.searching=!1;this.activeView={kind:"home"};this.rawMode=!1;this.rawContent="";this.saving=!1;this.statusMessage="";this.errorMessage="";this.loaded=!1}static{this.properties={transport:{attribute:!1},initialPageId:{type:String},initialSkillId:{type:String},initialDraftId:{type:String}}}get activePageId(){return this.activeView.kind==="page"?this.activeView.pageId:void 0}static{this.styles=[T,y`
      :host {
        display: block;
        container-type: inline-size;
        height: 100%;
        min-height: 480px;
        box-sizing: border-box;
        background: var(--vscode-editor-background, #FFFFFF);
        color: var(--vscode-foreground, #0F172A);
      }
      .shell {
        display: grid;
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
      @container (max-width: 860px) {
        .shell {
          grid-template-columns: 220px minmax(0, 1fr);
        }
        .pane-context {
          display: none;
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
      .toolbar-actions {
        display: flex;
        align-items: center;
        gap: 6px;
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
    `]}updated(e){e.has("transport")&&this.transport&&this.transport!==this.lastTransport&&(this.lastTransport=this.transport,this.bootstrap())}async bootstrap(){let e=this.transport;if(e){this.errorMessage="";try{let[t,n]=await Promise.all([e.listTools().catch(()=>[]),e.listSkills()]);this.skills=n,this.canListDrafts=t.includes("list_drafts");let o=await Promise.all(n.map(async a=>{try{let d=await e.listInstances(a.id);return[a.id,d.instances]}catch{return[a.id,[]]}}));this.instancesBySkill=Object.fromEntries(o),this.canListDrafts?this.drafts=await e.listDrafts().catch(()=>[]):this.drafts=[],this.loaded=!0,this.initialPageId?await this.openPage(this.initialPageId):this.initialSkillId?this.openSkill(this.initialSkillId):this.initialDraftId&&await this.openDraft(this.initialDraftId)}catch(t){this.errorMessage=t instanceof Error?t.message:String(t)}}}async onSearchInput(e){let t=e.target.value;this.searchQuery=t;let n=t.trim();if(!n||!this.transport){this.searchHits=[];return}this.searching=!0;try{let o=await this.transport.search(n);this.searchHits=o.hits}catch(o){this.errorMessage=o instanceof Error?o.message:String(o)}finally{this.searching=!1}}async openPage(e){let t=this.transport;if(t){this.errorMessage="",this.statusMessage="",this.activeView={kind:"page",pageId:e},this.rawMode=!1;try{let[n,o]=await Promise.all([t.expand(e,!0,!0),t.neighbours(e,"both").catch(()=>({page_id:e,inbound:[],outbound:[]}))]);this.activePage=n,this.neighbours=o;let a=n.page?.skill??e.split("/")[1]??"",d=this.skills.find(l=>l.id===a)??Xr(a);this.activePageModel=xt(n,d),this.rawContent=n.content??n.body??""}catch(n){this.errorMessage=n instanceof Error?n.message:String(n)}}}openSkill(e){this.errorMessage="",this.statusMessage="",this.activeView={kind:"skill",skillId:e},this.rawMode=!1,this.activePage=void 0,this.activePageModel=void 0,this.neighbours=void 0}async openDraft(e){let t=this.transport;if(t){this.errorMessage="",this.statusMessage="",this.activeView={kind:"draft",draftId:e};try{this.activeDraft=await t.getDraft(e),this.neighbours=void 0}catch(n){this.errorMessage=n instanceof Error?n.message:String(n)}}}async openWikilink(e){let t=this.transport;if(t)try{let n=await t.resolve(e);n.exists&&n.page?.page_id?await this.openPage(n.page.page_id):this.errorMessage=`Unresolved wikilink: ${e}`}catch(n){this.errorMessage=n instanceof Error?n.message:String(n)}}async saveRaw(){let e=this.transport,t=this.activePage;if(!(!e||!t?.page?.page_id)){this.saving=!0,this.errorMessage="",this.statusMessage="";try{let n=this.skills.find(a=>a.id===t.page?.skill),o=await e.updatePage(t.page.page_id,this.rawContent,t.content_sha256??"",n?.autonomy);if(o.held_for_review)this.statusMessage="Change held for review as a pending draft.";else{let a=await e.expand(t.page.page_id,!0,!0);this.activePage=a;let d=a.page?.skill??t.page.skill,l=this.skills.find(p=>p.id===d)??Xr(d);this.activePageModel=xt(a,l),this.rawContent=a.content??a.body??"",this.statusMessage=`Saved${o.new_version?` (${o.new_version})`:""}.`}}catch(n){this.errorMessage=n instanceof Error?n.message:String(n)}finally{this.saving=!1}}}async approveDraft(e){if(this.transport)try{await this.transport.promoteDraft(e),this.drafts=this.drafts.filter(t=>t.draft_id!==e),this.statusMessage=`Draft ${e} approved.`,this.activeDraft=void 0,this.activeView={kind:"home"}}catch(t){this.errorMessage=t instanceof Error?t.message:String(t)}}async discardDraft(e){if(this.transport)try{await this.transport.discardDraft(e),this.drafts=this.drafts.filter(t=>t.draft_id!==e),this.statusMessage=`Draft ${e} discarded.`,this.activeDraft=void 0,this.activeView={kind:"home"}}catch(t){this.errorMessage=t instanceof Error?t.message:String(t)}}toggleSkillExpanded(e){this.expandedSkills={...this.expandedSkills,[e]:!this.expandedSkills[e]}}buildOverview(){let e=[{id:"open",title:"Skills",tone:"neutral",headline:`${this.skills.length} skill${this.skills.length===1?"":"s"}`,empty:"No skills loaded yet.",items:this.skills.slice(0,6).map(t=>({key:`skill:${t.id}`,label:t.title??t.id,detail:t.summary??t.description,tone:"neutral"}))}];return this.canListDrafts&&e.push({id:"decisions",title:"Pending Drafts",tone:this.drafts.length?"attention":"ok",headline:this.drafts.length?`${this.drafts.length} waiting for review`:"All caught up",empty:"No drafts waiting for review.",items:this.drafts.map(t=>({key:`draft:${t.draft_id}`,label:t.target_page_id,detail:t.reason??t.author,tone:"attention"}))}),{updatedAt:new Date().toISOString(),focusOn:!1,tiles:e}}buildContextDetails(){let e=this.activePage;if(!e?.page)return;let t=Object.entries(e.frontmatter??{}).slice(0,8).map(([n,o])=>({k:n,v:String(o??"")}));return{rootEventId:"explorer",nodeId:e.page.page_id,detail:{kindLabel:e.page.page_kind,title:typeof e.frontmatter.title=="string"?e.frontmatter.title:e.page.slug??e.page.page_id,rows:[...t,...e.page.last_written_by?[{k:"Last written by",v:e.page.last_written_by}]:[]],sideTitle:"Skill",side:[{k:"Skill",v:e.page.skill}]}}}onPageMessage(e){let t=e.detail;if(t.type==="show-raw")this.rawMode=!0;else if(t.type==="open-wikilink")this.openWikilink(t.wikilink);else if(t.type==="open-page"||t.pageId){let n=t.pageId;n&&this.openPage(n)}else if(t.type==="view-skill"){let n=this.activePage?.page?.skill;n&&this.openSkill(n)}}onOverviewMessage(e){let t=e.detail;t.type==="refresh"?this.bootstrap():t.type==="open"&&t.key&&(t.key.startsWith("skill:")?this.openSkill(t.key.slice(6)):t.key.startsWith("draft:")?this.openDraft(t.key.slice(6)):t.key.startsWith("page:")&&this.openPage(t.key.slice(5)))}renderCatalogue(){return i`
      <aside class="pane-catalogue" aria-label="Knowledge catalogue">
        <div class="brand-row">
          <button
            class="home-btn"
            @click=${()=>{this.activeView={kind:"home"},this.rawMode=!1}}
          >
            Escurel Explorer
          </button>
          <span class="chip">${this.skills.length}</span>
        </div>

        <input
          class="search-input"
          type="search"
          placeholder="Search knowledge…"
          aria-label="Search knowledge"
          .value=${this.searchQuery}
          @input=${this.onSearchInput}
        />

        ${this.searchQuery.trim()?i`
              <section>
                <div class="section-heading">
                  <span>Search results</span>
                  <span>${this.searching?"\u2026":this.searchHits.length}</span>
                </div>
                ${this.searchHits.length?this.searchHits.map(e=>i`
                        <button
                          class="search-hit"
                          @click=${()=>void this.openPage(e.page_id)}
                        >
                          <span class="hit-title">${e.slug??e.page_id}</span>
                          <span class="hit-snippet">${e.snippet}</span>
                        </button>
                      `):i`<p class="muted">No matching pages.</p>`}
              </section>
            `:c}

        <section>
          <div class="section-heading"><span>Skills</span></div>
          <ul class="list">
            ${this.skills.map(e=>{let t=this.instancesBySkill[e.id]??[],n=!!this.expandedSkills[e.id],o=this.activeView.kind==="skill"&&this.activeView.skillId===e.id;return i`
                <li class="skill-group">
                  <button
                    class=${`skill-row ${o?"active":""}`}
                    @click=${()=>{this.toggleSkillExpanded(e.id),this.openSkill(e.id)}}
                  >
                    <span>${n?"\u25BE":"\u25B8"} ${e.title??e.id}</span>
                    <span class="count-badge">${t.length}</span>
                  </button>
                  ${n?i`
                        <ul class="list instance-list">
                          ${t.map(a=>{let d=this.activeView.kind==="page"&&this.activeView.pageId===a.page_id,l=typeof a.frontmatter.title=="string"?a.frontmatter.title:a.page_id.split("/").pop()??a.page_id;return i`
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
              `})}
          </ul>
        </section>

        ${this.canListDrafts?i`
              <section class="drafts-section">
                <div class="section-heading">
                  <span>Pending Drafts</span>
                  <span class="count-badge">${this.drafts.length}</span>
                </div>
                ${this.drafts.length?i`
                      <ul class="list">
                        ${this.drafts.map(e=>{let t=this.activeView.kind==="draft"&&this.activeView.draftId===e.draft_id;return i`
                            <li>
                              <button
                                class=${`draft-item ${t?"active":""}`}
                                @click=${()=>void this.openDraft(e.draft_id)}
                              >
                                <span>${e.target_page_id.split("/").pop()??e.draft_id}</span>
                              </button>
                            </li>
                          `})}
                      </ul>
                    `:i`<p class="muted">No pending drafts.</p>`}
              </section>
            `:c}
      </aside>
    `}renderDocument(){let e=this.activeView,t=i`
      ${this.errorMessage?i`<div class="banner error" role="alert">${this.errorMessage}</div>`:c}
      ${this.statusMessage?i`<div class="banner" role="status">${this.statusMessage}</div>`:c}
    `;if(e.kind==="home")return i`
        <main class="pane-document">
          ${t}
          <escurel-overview
            .view=${this.loaded?this.buildOverview():void 0}
            @escurel-message=${this.onOverviewMessage}
          ></escurel-overview>
        </main>
      `;if(e.kind==="skill"){let n=this.skills.find(a=>a.id===e.skillId),o=n?Er(n,this.instancesBySkill[n.id]??[],[]):void 0;return i`
        <main class="pane-document">
          ${t}
          <escurel-skill-page
            .model=${o}
            @escurel-message=${a=>{a.detail.type==="open-page"&&a.detail.pageId&&this.openPage(a.detail.pageId)}}
          ></escurel-skill-page>
        </main>
      `}if(e.kind==="draft"){let n=this.activeDraft;return i`
        <main class="pane-document">
          ${t}
          ${n?i`
                <div class="draft-header">
                  <div>
                    <strong>Draft: ${n.target_page_id}</strong>
                    <div class="muted">
                      ${n.author}${n.reason?` \xB7 ${n.reason}`:""}
                    </div>
                  </div>
                  <div class="toolbar-actions">
                    <button
                      class="primary draft-approve"
                      @click=${()=>void this.approveDraft(n.draft_id)}
                    >
                      Approve
                    </button>
                    <button
                      class="draft-discard"
                      @click=${()=>void this.discardDraft(n.draft_id)}
                    >
                      Discard
                    </button>
                  </div>
                </div>
                <escurel-review-preview
                  .view=${{sections:[{id:"draft-summary",title:"Review summary",blocks:[{type:"facts",rows:[{label:"Target",value:n.target_page_id},{label:"Author",value:n.author},{label:"Status",value:n.status},...n.reason?[{label:"Reason",value:n.reason}]:[],...n.base_sha256?[{label:"Base SHA",value:n.base_sha256.slice(0,16)}]:[]]}]}],actions:[],forms:[]}}
                ></escurel-review-preview>
                <div class="draft-diff">
                  <div class="section-heading"><span>Proposed content</span></div>
                  <pre>${n.content}</pre>
                </div>
              `:i`<p class="muted loading-note">Loading draft…</p>`}
        </main>
      `}return i`
      <main class="pane-document">
        <div class="doc-toolbar">
          <span class="muted">${e.pageId}</span>
          <div class="toolbar-actions">
            <button
              class="toggle-raw"
              @click=${()=>{this.rawMode=!this.rawMode}}
            >
              ${this.rawMode?"Page view":"Raw Markdown"}
            </button>
            ${this.rawMode?i`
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
        ${this.rawMode?i`
              <div class="raw-wrap">
                <textarea
                  class="raw-editor"
                  aria-label="Raw Markdown editor"
                  .value=${this.rawContent}
                  @input=${n=>{this.rawContent=n.target.value}}
                ></textarea>
              </div>
            `:i`
              <escurel-page-as-ui
                .model=${this.activePageModel}
                @escurel-message=${this.onPageMessage}
              ></escurel-page-as-ui>
            `}
      </main>
    `}renderContextRail(){let e=this.buildContextDetails(),t=this.neighbours?.inbound??[],n=this.neighbours?.outbound??[],o=this.activePage,a=this.activeView,d=a.kind==="skill"?this.skills.find(l=>l.id===a.skillId):void 0;return i`
      <aside class="pane-context" aria-label="Context rail">
        ${e?i`<escurel-details .shown=${e}></escurel-details>`:i`
              <div class="context-card">
                <h3>
                  ${a.kind==="draft"?"Draft context":a.kind==="skill"?"Skill context":"Workspace"}
                </h3>
                <dl class="meta-dl">
                  ${a.kind==="draft"&&this.activeDraft?i`
                        <dt>Target</dt>
                        <dd>${this.activeDraft.target_page_id}</dd>
                        <dt>Status</dt>
                        <dd>${this.activeDraft.status}</dd>
                        <dt>Author</dt>
                        <dd>${this.activeDraft.author}</dd>
                      `:d?i`
                          <dt>Skill</dt>
                          <dd>${d.id}</dd>
                          <dt>Records</dt>
                          <dd>${(this.instancesBySkill[d.id]??[]).length}</dd>
                          <dt>Review</dt>
                          <dd>${d.autonomy??"review"}</dd>
                        `:i`
                          <dt>Skills</dt>
                          <dd>${this.skills.length}</dd>
                          ${this.canListDrafts?i`<dt>Pending drafts</dt>
                                <dd>${this.drafts.length}</dd>`:c}
                        `}
                </dl>
              </div>
            `}

        ${o?.page?i`
              <div class="context-card">
                <h3>Provenance</h3>
                <dl class="meta-dl">
                  <dt>Skill</dt>
                  <dd>${o.page.skill}</dd>
                  <dt>Review</dt>
                  <dd>${this.skills.find(l=>l.id===o.page?.skill)?.autonomy??"review"}</dd>
                  ${o.content_sha256?i`<dt>SHA-256</dt>
                        <dd>${o.content_sha256.slice(0,16)}</dd>`:c}
                </dl>
              </div>
            `:c}

        <div class="context-card">
          <h3>Backlinks (${t.length})</h3>
          ${t.length?i`
                <ul class="list">
                  ${t.map(l=>i`
                      <li>
                        <button
                          class="edge-link"
                          @click=${()=>void this.openPage(l.page_id)}
                        >
                          <span>← ${l.title??l.page_id}</span>
                        </button>
                      </li>
                    `)}
                </ul>
              `:i`<p class="muted">No inbound backlinks.</p>`}
        </div>

        <div class="context-card">
          <h3>Outbound links (${n.length})</h3>
          ${n.length?i`
                <ul class="list">
                  ${n.map(l=>i`
                      <li>
                        <button
                          class="edge-link"
                          @click=${()=>void this.openPage(l.page_id)}
                        >
                          <span>→ ${l.title??l.page_id}</span>
                        </button>
                      </li>
                    `)}
                </ul>
              `:i`<p class="muted">No outbound links.</p>`}
        </div>
      </aside>
    `}render(){return i`
      <div class="shell">
        ${this.renderCatalogue()} ${this.renderDocument()} ${this.renderContextRail()}
      </div>
    `}};u([v({attribute:!1})],A.prototype,"transport",2),u([v({type:String})],A.prototype,"initialPageId",2),u([v({type:String})],A.prototype,"initialSkillId",2),u([v({type:String})],A.prototype,"initialDraftId",2),u([g()],A.prototype,"skills",2),u([g()],A.prototype,"instancesBySkill",2),u([g()],A.prototype,"expandedSkills",2),u([g()],A.prototype,"drafts",2),u([g()],A.prototype,"canListDrafts",2),u([g()],A.prototype,"searchQuery",2),u([g()],A.prototype,"searchHits",2),u([g()],A.prototype,"searching",2),u([g()],A.prototype,"activeView",2),u([g()],A.prototype,"activePage",2),u([g()],A.prototype,"activePageModel",2),u([g()],A.prototype,"activeDraft",2),u([g()],A.prototype,"neighbours",2),u([g()],A.prototype,"rawMode",2),u([g()],A.prototype,"rawContent",2),u([g()],A.prototype,"saving",2),u([g()],A.prototype,"statusMessage",2),u([g()],A.prototype,"errorMessage",2),u([g()],A.prototype,"loaded",2);function Xr(s){return{id:s||"page",description:"",required_frontmatter:[],optional_frontmatter:[],is_event_typed:!1,visibility:"public",owner_field:null,backend:{kind:"git"},capabilities:{writable:!0,granularity:"page",search:"hybrid",supports_crdt:!1},layer:"overlay",autonomy:"review"}}customElements.get("escurel-knowledge-explorer")||customElements.define("escurel-knowledge-explorer",A);var Jr=[{kind:"tool_call",glyph:"\u2192",word:"Tool call",plural:"Tool calls"},{kind:"tool_result",glyph:"\u2190",word:"Result",plural:"Results"},{kind:"message",glyph:"\xB6",word:"Message",plural:"Messages"},{kind:"error",glyph:"!",word:"Error",plural:"Errors"},{kind:"command",glyph:"$",word:"Command",plural:"Commands"}],Zr=new Map(Jr.map(s=>[s.kind,s])),ge=class extends x{constructor(){super(...arguments);this.hiddenKinds=new Set}static{this.styles=[T,y`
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
    `]}willUpdate(e){e.has("state")&&this.state?.status!=="ready"&&(this.cursor=void 0)}shown(e){return e.filter(t=>!this.hiddenKinds.has(t.kind))}toggle(e){let t=new Set(this.hiddenKinds);t.has(e)?t.delete(e):t.add(e),this.hiddenKinds=t,this.cursor=void 0}step(e,t){t!==0&&(this.cursor=Math.min(Math.max(0,e),t-1))}async begin(e){this.step(0,e),await this.updateComplete,this.renderRoot.querySelector(".step-next")?.focus()}onKey(e,t){if(this.cursor===void 0)return;let o={ArrowRight:this.cursor+1,ArrowDown:this.cursor+1,ArrowLeft:this.cursor-1,ArrowUp:this.cursor-1,Home:0,End:t-1}[e.key];o!==void 0&&(e.preventDefault(),this.step(o,t))}render(){let e=this.state;if(!e||e.status==="loading")return i`<p class="note" role="status">Loading the transcript…</p>`;if(e.status!=="ready")return i`<p
        class="transcript-empty ${e.status==="error"?"failed":""}"
        role=${e.status==="error"?"alert":"status"}
      >
        ${e.message}
      </p>`;if(e.records.length===0)return i`<p class="transcript-empty" role="status">The transcript is empty.</p>`;let t=this.shown(e.records),n=this.cursor!==void 0,o=n?t.slice(0,this.cursor+1):t,a=n?t[this.cursor]:void 0,d=new Set(e.records.map(l=>l.attempt)).size;return i`
      <div class="toolbar">
        <div class="kinds" role="group" aria-label="Show kinds">
          ${Jr.map(({kind:l,plural:p})=>{let h=e.records.filter(m=>m.kind===l).length;return h?i`<button
                  class="kind-filter"
                  aria-pressed=${this.hiddenKinds.has(l)?"false":"true"}
                  @click=${()=>this.toggle(l)}
                >
                  ${p} (${h})
                </button>`:c})}
        </div>
        <div class="stepper" role="group" aria-label="Replay">
          ${n?i`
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
                    ${Zr.get(a.kind).word}</span
                  >
                `:i`<button
                  aria-disabled=${t.length===0?"true":c}
                  @click=${()=>void this.begin(t.length)}
                >
                  Step through
                </button>`}
        </div>
      </div>
      ${t.length===0?i`<p class="transcript-empty">Every kind is hidden. Turn one back on above.</p>`:i`<ol
              class="records"
              aria-label="Transcript"
              tabindex=${n?"0":c}
              @keydown=${l=>this.onKey(l,t.length)}
            >
              ${o.map(l=>{let p=Zr.get(l.kind);return i`<li
                  class="record ${l.kind==="error"?"error":""}"
                  data-kind=${l.kind}
                  aria-current=${a&&a.i===l.i?"step":c}
                >
                  <span class="offset"
                    >${l.offsetMs!==void 0?`+${Rt(l.offsetMs,{tenths:!0})}`:""}</span
                  >
                  <span class="kind"
                    ><span class="glyph" aria-hidden="true">${p.glyph}</span>${p.word}</span
                  >
                  ${l.name?i`<span class="name" title=${l.digest??""}>${l.name}</span>`:c}
                  ${d>1||l.attempt>1?i`<span class="when">attempt ${l.attempt}</span>`:c}
                  <span class="summary">${l.summary}</span>
                </li>`})}
            </ol>`}
    `}};u([v({attribute:!1})],ge.prototype,"state",2),u([g()],ge.prototype,"hiddenKinds",2),u([g()],ge.prototype,"cursor",2);customElements.define("escurel-run-transcript",ge);function es(s){if(s<1024)return`${s} B`;let r=e=>String(Math.round(e*10)/10);return s<1024*1024?`${r(s/1024)} KB`:`${r(s/(1024*1024))} MB`}function ts(s){if(s<1)return"< 1 ms";if(s<1e3)return`${Math.round(s)} ms`;let r=s/1e3;if(r<60)return`${Math.round(r*10)/10} s`;let e=Math.round(r);return`${Math.floor(e/60)} min ${e%60} s`}var Jn={list_inbox:"Read the inbox",list_events:"Read events",list_instances:"Looked up records",list_skills:"Read the skills",query_instance:"Queried records",expand:"Opened a page",read_page:"Read a page",search:"Searched",resolve:"Followed a link",neighbours:"Looked at related pages",create_draft:"Proposed a change",update_page:"Changed a page",capture_event:"Filed an event",assign_event:"Handed an event on",apply_op:"Edited a page",close_session:"Saved its edits",report_progress:"Reported progress"};function eo(s){let r=Jn[s];if(r)return r;let e=s.replace(/[_-]+/g," ").trim();return e?e.charAt(0).toUpperCase()+e.slice(1):"Tool call"}var to="The gateway records the size and timing of each call, not its arguments or its result.",ro="Open a step to see what it asked and what came back. Both are shortened, and credentials are removed.";function os(s){return s.some(r=>r.argsSummary||r.resultSummary)?ro:to}function rs(s){if(!s)return"";try{return JSON.stringify(JSON.parse(s),null,2)}catch{return s}}function ss(s){if(s<=0)return"0";if(s<1e3)return`${Math.round(s)} ms`;if(s<6e4)return`${Math.round(s/100)/10} s`;let r=Math.round(s/1e3),e=Math.floor(r/60),t=r%60;return t===0?`${e} min`:`${e} min ${t} s`}var so=1,no=90,ns=[1,2,5,10,20,50,100,200,500,1e3,2e3,5e3,1e4,15e3,3e4,6e4,12e4,3e5,6e5,18e5,36e5],oo=1e4,io=5;function Et(s){let r=s.map(e=>z(e.at)?.getTime());if(!(s.length===0||r.some(e=>e===void 0)))return r}function Ct(s){return s.length>1&&s.every(r=>r===s[0])}function is(s,r,e){let t=Math.min(...s),n=z(e)?.getTime();if(n===void 0||n>=t)return t;let o=Math.max(...r.map((d,l)=>s[l]+d.durationMs));return t-n>Math.max(oo,(o-t)*io)?t:n}function as(s,r){let e=Et(s);if(!e||Ct(e))return;let t=is(e,s,r),n=Math.max(...s.map((o,a)=>e[a]+o.durationMs));return{zero:t,totalMs:Math.max(n-t,1)}}function ds(s){let r=Et(s);return r&&Ct(r)?`All ${s.length} steps ran within the same second.`:void 0}function ls(s,r){let e=as(s,r);if(!e)return;let t=ns.find(o=>e.totalMs/o<=5)??ns.at(-1),n=[];for(let o=0;o<=e.totalMs;o+=t){let a=o/e.totalMs*100;a<=no&&n.push({percent:a,label:ss(o)})}return{totalMs:e.totalMs,ticks:n,endLabel:ss(e.totalMs)}}function cs(s,r){let e=Et(s),t=z(r)?.getTime(),n=t!==void 0&&e&&!Ct(e)?is(e,s,r):t,o=s.reduce((d,l)=>Math.max(d,l.durationMs),0),a=as(s,r);return s.map(d=>{let l=z(d.at)?.getTime(),p=d.status==="error"||d.status==="rejected",h=o>0?Math.round(d.durationMs/o*100):0,m=0,w=h;return a&&l!==void 0&&(w=Math.min(100,Math.max(d.durationMs/a.totalMs*100,so)),m=Math.min((l-a.zero)/a.totalMs*100,100-w)),{seq:d.seq,tool:d.tool,label:eo(d.tool),outcome:d.status==="error"?"failed":d.status,failed:p,detail:d.errorCode??"",offset:n!==void 0&&l!==void 0?`+${ts(Math.max(0,l-n))}`.replace("+< 1 ms","+0 ms"):"",duration:ts(d.durationMs),barPercent:h,leftPercent:m,widthPercent:w,sizes:`sent ${es(d.bytes.request)} \xB7 received ${es(d.bytes.response)}`,args:rs(d.argsSummary),result:rs(d.resultSummary)}})}var ps={ATTRIBUTE:1,CHILD:2,PROPERTY:3,BOOLEAN_ATTRIBUTE:4,EVENT:5,ELEMENT:6},us=s=>(...r)=>({_$litDirective$:s,values:r}),tt=class{constructor(r){}get _$AU(){return this._$AM._$AU}_$AT(r,e,t){this._$Ct=r,this._$AM=e,this._$Ci=t}_$AS(r,e){return this.update(r,e)}update(r,e){return this.render(...e)}};var It=class extends tt{constructor(e){super(e);this.prev=new Map;if(e.type!==ps.ELEMENT)throw new Error("cspStyle() can only be used in element position (<div ${cspStyle(...)}>).")}render(e){return N}update(e,[t]){let o=e.element.style,a=new Map;for(let[d,l]of Object.entries(t))l==null||l===""||a.set(d,String(l));for(let d of this.prev.keys())a.has(d)||o.removeProperty(d);for(let[d,l]of a)this.prev.get(d)!==l&&o.setProperty(d,l);return this.prev=a,N}},L=us(It);var ao=s=>s.slice(-6);function hs(s){let r=s.targetPageId?q(s.targetPageId):"";return{title:s.skill&&r?`${s.skill} on ${r}`:s.skill||`Run ${ao(s.runId)}`,id:s.runId}}var lo=new Set(["processed","failed","dead_letter","cancelled"]);function gs(s,r){return s==="in_progress"&&lo.has(r)?"unfinished":s}var rt=s=>Math.round(s).toLocaleString("en-US");function ms(s){let r=(e,t)=>`${e.toFixed(1).replace(/\.0$/,"")}${t}`;return s<1e3?String(Math.round(s)):s<1e6?r(s/1e3,"k"):r(s/1e6,"M")}function co(s){return s===0?"$0":s>=1?`$${s.toFixed(2)}`:`$${Number(s.toPrecision(2))}`}var po="cost unavailable";function fs(s){let r=s.costUsd!==void 0?co(s.costUsd):po,e=s.model?`model ${s.model}`:void 0,t=`${rt(s.inputTokens)} input tokens`,n=`${rt(s.outputTokens)} output tokens`;return{text:[`${ms(s.inputTokens)} in`,`${ms(s.outputTokens)} out`,r].filter(Boolean).join(" \xB7 "),label:`Cost: ${[t,n,r,e].filter(Boolean).join(", ")}`,title:[`Input ${rt(s.inputTokens)} tokens`,`output ${rt(s.outputTokens)} tokens`,r,e].filter(Boolean).join(" \xB7 ")}}var Mt=8192;function Pt(s){if(!s.trim())return"Write a message first.";if(new TextEncoder().encode(s).length>Mt)return"The message is too long: at most 8 KiB."}var uo={completed:"\u2713",in_progress:"\u25D0",pending:"\u25CB",blocked:"!",unfinished:"\u25CC"},ho=s=>{switch(zr(s)){case"check":return Z();case"sync":return pe();case"cross":return qe();default:return ce()}},F=class extends x{constructor(){super(...arguments);this.tab="details";this.steerText="";this.steerPending=!1;this.transcriptAsked=!1;this.loadingMore=!1;this.controlPending=!1}static{this.styles=[T,Ze,y`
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
    `]}willUpdate(e){e.has("view")&&(this.loadingMore=!1,this.confirming=void 0,this.releaseControls(),this.transcriptAsked&&this.transcript?.status==="pending"&&this.view&&this.view.status!=="running"&&this.send({type:"load-transcript"})),e.has("steerReply")&&this.steerReply&&(this.steerPending=!1,this.steerReply.sent&&(this.steerText=""))}openTab(e,t=!1){this.tab=e,e==="transcript"&&!this.transcriptAsked&&(this.transcriptAsked=!0,this.transcript={status:"loading"},this.send({type:"load-transcript"})),t&&this.updateComplete.then(()=>this.renderRoot.querySelector(`#tab-${e}`)?.focus())}onTabKey(e){let t=e.key==="ArrowRight"||e.key==="ArrowLeft"?this.tab==="details"?"transcript":"details":e.key==="Home"?"details":e.key==="End"?"transcript":void 0;t&&(e.preventDefault(),this.openTab(t,!0))}sendSteer(){if(this.steerPending)return;let e=Pt(this.steerText);this.steerProblem=e,!e&&(this.steerPending=!0,this.steerReply=void 0,this.send({type:"steer",text:this.steerText}))}heldBySection(e){let t=e.heldBy;if(!t)return c;let n=_t(t.until);return i`<div data-testid="run-held-by">
      Taken by
      ${t.runtime===void 0?"a runtime (an admin sees which)":t.pageId?i`runtime
                <button
                  class="link"
                  title=${`Open ${t.pageId}`}
                  @click=${()=>this.send({type:"open-page",pageId:t.pageId})}
                >
                  ${t.runtime}
                </button>`:i`runtime ${t.runtime}`}
      ${n?i`· lease until ${n}`:c}
    </div>`}steerSection(e){let t=e.steer;if(!t||e.status!=="running")return c;if(!t.available)return i`<section class="steer" aria-label="Steer this run">
        <p class="steer-unavailable">${t.reason}</p>
      </section>`;let n=new TextEncoder().encode(this.steerText).length;return i`<section class="steer" aria-label="Steer this run">
      <label for="steer-text">Steer this run</label>
      <p class="steer-hint" id="steer-hint">
        The agent reads your message as its next turn, without starting over. Ctrl+Enter sends.
      </p>
      ${t.hint?i`<p class="steer-unknown">${t.hint}</p>`:c}
      <textarea
        id="steer-text"
        class="steer-text"
        aria-label="Message for the running agent"
        aria-describedby="steer-hint${this.steerProblem?" steer-problem":""}"
        aria-invalid=${this.steerProblem?"true":c}
        .value=${this.steerText}
        @input=${o=>{this.steerText=o.target.value,this.steerProblem&&(this.steerProblem=Pt(this.steerText))}}
        @keydown=${o=>{o.key==="Enter"&&(o.ctrlKey||o.metaKey)&&(o.preventDefault(),this.sendSteer())}}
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
          >${n.toLocaleString("en-US")} / ${Mt.toLocaleString("en-US")}
          bytes</span
        >
        ${this.steerProblem?i`<span class="steer-problem" id="steer-problem" role="alert"
                >${this.steerProblem}</span
              >`:this.steerReply?i`<span
                  class="steer-reply ${this.steerReply.sent?"":"failed"}"
                  role=${this.steerReply.sent?"status":"alert"}
                  >${this.steerReply.message}</span
                >`:c}
      </div>
    </section>`}injectionsSection(e){return e.injections?.length?i`<section aria-label="Messages sent to the run">
      <h2>Messages sent to the run</h2>
      ${e.injections.map(t=>i`<div class="injection">
            <div class="injection-meta">
              #${t.n}${t.requestedBy?i` · from ${t.requestedBy}`:c}${t.at?i` · ${Ge(t.at)}`:c}
            </div>
            <pre class="injection-text">${t.text}</pre>
          </div>`)}
    </section>`:c}disconnectedCallback(){clearTimeout(this.pendingTimer),super.disconnectedCallback()}releaseControls(){clearTimeout(this.pendingTimer),this.controlPending=!1}axis(e){let t=ls(e.calls,e.startedAt);if(!t){let n=ds(e.calls);return n?i`<p class="trace-same-time">${n}</p>`:c}return i`<div class="trace-axis" aria-hidden="true">
      ${t.ticks.map((n,o)=>i`<span class="tick ${o===0?"first":""}" ${L({left:`${n.percent}%`})}
            >${n.label}</span
          >`)}
      <span class="axis-end">${t.endLabel}</span>
    </div>`}onControl(e,t){if(!(!t.enabled||this.controlPending)){if(ee(t.action)&&this.confirming!==t.action){this.confirming=t.action;return}this.confirming=void 0,this.controlPending=!0,clearTimeout(this.pendingTimer),this.pendingTimer=setTimeout(()=>this.releaseControls(),5e3),t.action==="fix-skill"&&e.skill?this.send({type:"view-skill",skill:e.skill}):this.send({type:"run-control",action:t.action,runId:e.runId})}}loadMore(e){this.loadingMore||(this.loadingMore=!0,this.requestUpdate(),this.send({type:"load-more-calls",after:e}))}send(e){this.dispatchEvent(new CustomEvent("escurel-message",{detail:e,bubbles:!0,composed:!0}))}controlHint(e){let t=(e.controls??[]).find(n=>!n.enabled&&n.disabledReason)?.disabledReason;return t?i`<p class="control-hint" id="control-hint">${t}</p>`:c}render(){if(this.error)return i`
        <div class="status-message error" role="alert">
          ${this.error.message}
          ${this.error.canReconnect?i`<button class="reconnect" @click=${()=>this.send({type:"refresh"})}>
                  Reconnect
                </button>`:i`<span>Close this panel and open the run again.</span>`}
        </div>
      `;let e=this.view;return e?i`
      <header>
        <h1>${hs(e).title}</h1>
        <span class="chip status-chip ${e.tone}"
          >${ho(e.status)}${Ue(e.status)}</span
        >
        ${e.usage?(()=>{let t=fs(e.usage);return i`<span
                  class="chip cost-chip"
                  aria-label=${t.label}
                  title=${t.title}
                  >${t.text}</span
                >`})():c}
        ${(e.controls??[]).length>0?i`<div class="controls" role="group" aria-label="Run controls">
                ${(e.controls??[]).map(t=>i`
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
        ${this.confirming&&ee(this.confirming)?Je(ee(this.confirming),()=>{let t=(e.controls??[]).find(n=>n.action===this.confirming);t&&this.onControl(e,t)},()=>this.confirming=void 0):c}
      </header>
      ${e.failure?i`<div class="failure-banner" role="alert">
              <strong>${e.status==="dead_letter"?"Gave up:":"Failed:"}</strong>
              ${e.failure}
            </div>`:c}
      <div class="meta">
        <span>${Br(e)}</span>
        ${e.skill?i`<button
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
        ${e.skillRevision?i`<p>
                ${e.skillRevision.pageId} ·
                ${e.skillRevision.version??"Version unavailable"}<br />SHA-256:
                ${e.skillRevision.sha256}
              </p>`:c}
        ${e.skillChanged?i`<p>Skill has changed since this run.</p>`:c}
        <p>${e.skillRevisionUnavailable}</p>
        ${e.skillImprovement?.available?i`<button class="jump propose-improvement" @click=${()=>this.send({type:"propose-skill-improvement"})}>Propose skill improvement</button>`:e.skillImprovement?i`<p>${e.skillImprovement.reason}</p>`:c}
      </section>
      ${e.traceId?i`<div class="trace">
              Trace id ${e.traceId}
              <button
                class="copy-trace"
                title=${e.traceId}
                @click=${()=>this.send({type:"copy-trace-id",traceId:e.traceId})}
              >
                Copy trace id
              </button>
            </div>`:c}
      ${e.targetPageId?i`<div>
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
      ${e.producedPageId?i`<div>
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
        ${["details","transcript"].map(t=>i`<button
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
      ${this.tab==="transcript"?i`<div role="tabpanel" id="panel-transcript" aria-labelledby="tab-transcript">
              <escurel-run-transcript .state=${this.transcript}></escurel-run-transcript>
            </div>`:this.detailsPanel(e)}
    `:i`<div class="status-message" role="status">Loading run…</div>`}outputsSection(e){let t=new Set,n=[...e.calls].reverse().filter(p=>{let h=p.output;return h?!h.draftId||h.disposition==="unconfirmed"?!0:t.has(h.draftId)?!1:(t.add(h.draftId),!0):!1}).reverse(),o=n.filter(p=>p.output?.disposition==="committed").length,a=n.filter(p=>p.output?.disposition==="proposed"&&!p.output.currentUnavailable).length,d=n.filter(p=>p.output?.disposition==="discarded").length,l=n.filter(p=>p.output?.disposition==="unconfirmed").length;return i`<section class="outputs" aria-label="Outputs">
      <h2>Outputs</h2>
      <p>
        ${n.length?i`Recorded: ${o} committed ${o===1?"change":"changes"};
              ${a} ${a===1?"draft":"drafts"} awaiting review; ${d}
              discarded; ${l} unconfirmed`:"No recorded outputs \u2014 outcome unknown"}
      </p>
      ${n.map(p=>i`<div>
            ${p.output.disposition} ·
            ${p.output.draftId||(p.output.branch?p.output.basePageId:p.output.pageId)?i`<button
                    class="link output-link"
                    @click=${()=>this.send({type:"open-output",seq:p.seq})}
                  >
                    ${p.output.draftId?"Review":p.output.branch?"Open current base page":"Open current page"}
                    ${q((p.output.branch?p.output.basePageId:p.output.pageId)??p.output.draftId)}
                  </button>`:p.output.currentUnavailable?"Recorded outcome; current page or draft unavailable":p.output.branch?"Current base page unavailable":"Unconfirmed tool outcome"}
            ${p.output.branch?i`<span>Overlay: ${p.output.pageId} (${p.output.branch})</span>`:c}
            ${p.output.version?i`<span> @ ${p.output.version}</span>`:c}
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
    </section>`}detailsPanel(e){return i`<div role="tabpanel" id="panel-details" aria-labelledby="tab-details">
      <section aria-label="Attempts">
        <h2>Attempts</h2>
        ${e.attempts.length?e.attempts.map(t=>i`
                  <div class="attempt">
                    <div class="attempt-line">
                      <strong>#${t.n}</strong
                      ><span
                        >${Ge(t.startedAt)||"\u2014"} →
                        ${Ge(t.endedAt)||"\u2014"}</span
                      ><span>· ${Yr(t.startedAt,t.endedAt)||"\u2014"}</span
                      ><span>· ${t.outcome}</span>
                    </div>
                    ${t.error?i`<div class="attempt-error">${t.error}</div>`:c}
                  </div>
                `):i`<p class="muted">${Nr(e.status)}</p>`}
      </section>
      ${this.injectionsSection(e)}
      <section aria-label="Plan">
        <h2>Plan</h2>
        ${e.plan.length?e.plan.map(t=>{let n=gs(t.status,e.status);return i`
                  <div class="plan-step ${n}">
                    <span class="glyph" aria-hidden="true">${uo[n]}</span
                    ><span>${t.step}</span
                    ><span class="step-status"
                      >${n==="unfinished"?"not finished":n.replace("_"," ")}</span
                    >
                  </div>
                `}):i`<p class="muted">${Or(e.status)}</p>`}
      </section>
      <section aria-label="What the agent did">
        <h2>What the agent did</h2>
        ${e.calls.length?i`<p class="timeline-note">
                Each bar shows when a step ran and how long it took. ${os(e.calls)}
              </p>`:c}
        ${this.axis(e)}
        ${e.calls.length?cs(e.calls,e.startedAt).map(t=>i`
                  <details class="tool-call ${t.failed?"failed":""}">
                    <summary>
                      <span class="call-seq">${t.seq}</span>
                      <span class="call-tool" title=${t.tool}>${t.label}</span>
                      <span class="call-outcome ${t.failed?"call-error":""}"
                        >${t.failed?"\u2715 ":"\u2713 "}${t.outcome}${t.detail?i` · ${t.detail}`:c}</span
                      >
                      <span class="call-duration">${t.duration}</span>
                      ${t.offset?i`<span class="call-offset">${t.offset}</span>`:c}
                      <span class="call-bar" aria-hidden="true"
                        ><span ${L({left:`${t.leftPercent}%`,width:`${t.widthPercent}%`})}></span
                      ></span>
                    </summary>
                    <div class="call-sizes">${t.sizes}</div>
                    ${t.args||t.result?i`<div class="call-detail">
                            ${t.args?i`<div class="call-detail-label">Asked</div>
                                    <pre class="call-detail-text">${t.args}</pre>`:c}
                            ${t.result?i`<div class="call-detail-label">
                                      ${t.failed?"Failed with":"Got back"}
                                    </div>
                                    <pre class="call-detail-text">${t.result}</pre>`:c}
                          </div>`:c}
                  </details>
                `):e.toolCallCount&&e.toolCallCount>0?i`<p class="calls-unavailable">
                  The agent made ${e.toolCallCount} calls; the details are not available for this
                  run
                </p>`:i`<p class="muted">The agent has not reported any steps.</p>`}
        ${typeof e.nextAfter=="number"?i`<button class="load-more" ?disabled=${this.loadingMore} @click=${()=>this.loadMore(e.nextAfter)}>Load more</button>`:c}
      </section>
      ${e.summary?i`<section>
              <h2>Summary</h2>
              <div class="summary">${e.summary}</div>
            </section>`:c}
    </div>`}};u([v({attribute:!1})],F.prototype,"view",2),u([v({attribute:!1})],F.prototype,"error",2),u([v({attribute:!1})],F.prototype,"transcript",2),u([v({attribute:!1})],F.prototype,"steerReply",2),u([g()],F.prototype,"tab",2),u([g()],F.prototype,"steerText",2),u([g()],F.prototype,"steerProblem",2),u([g()],F.prototype,"steerPending",2),u([g()],F.prototype,"controlPending",2),u([g()],F.prototype,"confirming",2);customElements.define("escurel-run-detail",F);var go={event:C`<path d="M9 1.5 3.5 9H8l-1 5.5L12.5 7H8z" />`,cascade:C`<path d="M3 2.5v4.5a2.5 2.5 0 0 0 2.5 2.5H12" /><path d="m9.5 7 2.5 2.5-2.5 2.5" />`,run:C`<circle cx="8" cy="8" r="6" /><path d="M6.8 5.6v4.8L10.6 8z" />`,changeset:C`<circle cx="4.5" cy="3.5" r="1.5" /><circle cx="4.5" cy="12.5" r="1.5" /><circle cx="11.5" cy="12.5" r="1.5" /><path d="M4.5 5v6M11.5 11V6.5A2 2 0 0 0 9.5 4.5H7.5" />`,page:C`<path d="M4 1.5h5l3 3v10H4z" /><path d="M9 1.5v3h3M6 8h4M6 10.5h4" />`};function vs(s){return C`<svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">${go[s]}</svg>`}function bs(){return C`<svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false"><circle cx="8" cy="5" r="2.6" /><path d="M2.8 14c.6-3 2.7-4.4 5.2-4.4s4.6 1.4 5.2 4.4" /></svg>`}var Hl=.4,ql=2.5;function xs(s){return Math.min(2.5,Math.max(.4,s))}function Ft(s,r,e){let t=xs(e);if(s.zoom===0)return{x:s.x,y:s.y,zoom:t};let n=t/s.zoom;return{x:r.x-(r.x-s.x)*n,y:r.y-(r.y-s.y)*n,zoom:t}}function ys(s,r,e=0,t=2.5){if(s.width<=0||s.height<=0||r.width<=0||r.height<=0)return{x:0,y:0,zoom:1};let n=Math.max(1,r.width-e*2),o=Math.max(1,r.height-e*2),a=n/s.width,d=o/s.height,l=Math.min(t,xs(Math.min(a,d))),p=s.width*l,h=s.height*l;return{x:(r.width-p)/2,y:(r.height-h)/2,zoom:l}}function ws(s,r,e,t=0){let n=r.x*s.zoom+s.x,o=(r.x+r.width)*s.zoom+s.x,a=r.y*s.zoom+s.y,d=(r.y+r.height)*s.zoom+s.y,l=t,p=e.width-t,h=t,m=e.height-t,w=s.x,b=s.y;return n<l?w=s.x+(l-n):o>p&&(w=s.x-(o-p)),a<h?b=s.y+(h-a):d>m&&(b=s.y-(d-m)),{x:w,y:b,zoom:s.zoom}}function ks(s,r){let e;s.kind==="run"?e="run":s.kind==="changeset"?e="changeset":s.kind==="draft"?e="page":e=s.id===r?"event":"cascade";let t=e==="page"?s.skill:e==="run"&&s.pageId?`on ${q(s.pageId,s.skill)}`:void 0;return{type:e,label:e,icon:e,accent:e,...t?{qualifier:t}:{}}}function $s(s){switch(s){case"processed":return{text:"done",icon:"check"};case"promoted":return{text:"applied",icon:"check"};case"inbox":return{text:"waiting",icon:"clock"};case"open":return{text:"open",icon:"clock"};case"planned":return{text:"plan ready",icon:"clock"};case"running":return{text:"running",icon:"sync"};case"failed":return{text:"failed",icon:"cross"};case"dead_letter":return{text:"gave up",icon:"cross"};case"cancelled":return{text:"cancelled",icon:"cross"};case"discarded":return{text:"discarded",icon:"cross"};default:return{text:s.replaceAll("_"," "),icon:"none"}}}function Ts(s){switch(s){case"processed":case"promoted":return"ok";case"failed":case"dead_letter":case"cancelled":case"discarded":return"bad";case"inbox":case"open":case"planned":case"running":return"wait";default:return"neutral"}}var _s=s=>s<.85;function mo(s){let r=s.lanes.map(t=>t.y).sort((t,n)=>t-n),e=t=>{let n=0;return r.forEach((o,a)=>{t.y+t.height/2>=o&&(n=a)}),n};return s.nodes.filter(t=>!t.hidden).map(t=>({n:t,lane:e(t)})).sort((t,n)=>t.lane-n.lane||t.n.x-n.n.x||t.n.y-n.n.y).map(t=>t.n)}function Rs(s,r){let e=mo(r);if(e.length===0)return;let t=new Map(s.nodes.map(a=>[a.id,a])),n=e.find(a=>t.get(a.id)?.needsYou);return n?n.id:(e.find(a=>a.id===s.rootEventId)??e[0])?.id}var Bt=(s,r,e)=>Math.min(e,Math.max(r,s)),Lt=24;function Ss(s,r,e){let{width:t,height:n}=s.bounds,o=t>e.width,a=e.height>0&&n>e.height,d=r?s.nodes.find(m=>m.id===r):void 0;if(!d||!o&&!a)return{x:0,y:0,zoom:1};let l=0;if(o){let m=s.nodes.filter(B=>!B.hidden&&B.x<d.x).reduce((B,K)=>B===void 0||K.x>B?K.x:B,void 0),w=d.x-Lt,b=m!==void 0?m-Lt:void 0,$=b!==void 0&&d.x+d.width+Lt-b<=e.width;l=Bt(-($?b:w),e.width-t,0)}let p=d.y+d.height/2,h=a?Bt(e.height/2-p,e.height-n,0):0;return{x:l,y:h,zoom:1}}function As(s,r,e){let t=(n,o,a)=>{let d=n*s.zoom;if(o<=0||d<=o)return;let l=o/d;return{size:l,pos:Bt(-a/d,0,1-l)}};return{h:t(r.width,e.width,s.x),v:t(r.height,e.height,s.y)}}function Es(s,r,e){if(e<=0)return 0;let t=new Set(s.nodes.filter(o=>!o.hidden).map(o=>o.x)),n=0;for(let o of t)o*r.zoom+r.x>=e&&(n+=1);return n}var bo=40,P=class extends x{constructor(){super(...arguments);this.clock=()=>new Date;this.focusedNodeId="";this.selectedNodeId="";this.hoveredNodeId="";this.viewport={x:0,y:0,zoom:1};this.isPanning=!1;this.firstViewApplied=!1;this.areaSize={width:0,height:0};this.panStart={x:0,y:0};this.viewportStart={x:0,y:0}}static{this.styles=[T,y`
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
    `]}willUpdate(e){if(this.selectedNodeId&&(e.has("view")||e.has("layout"))&&!this.view?.nodes.some(t=>t.id===this.selectedNodeId)&&(this.selectedNodeId=""),e.has("focus")||e.has("layout")){let t=this.layout?.nodes.filter(o=>!o.hidden)??[];t.some(o=>o.id===this.focusedNodeId)||(this.focusedNodeId=this.focus?.first&&t.some(o=>o.id===this.focus?.first)?this.focus.first:t[0]?.id??"")}}updated(){let e=this.shadowRoot?.querySelector(".canvas-area")??void 0;if(this.observeArea(e),this.firstViewApplied||!this.layout||!this.view||!e||!e.clientWidth)return;this.firstViewApplied=!0;let t=Ss(this.layout,Rs(this.view,this.layout),{width:e.clientWidth,height:e.clientHeight});queueMicrotask(()=>{this.viewport=t})}observeArea(e){if(e===this.observedArea||(this.resizeObserver?.disconnect(),this.observedArea=e,!e))return;let t=()=>{let n=this.observedArea;n&&(n.clientWidth!==this.areaSize.width||n.clientHeight!==this.areaSize.height)&&(this.areaSize={width:n.clientWidth,height:n.clientHeight})};queueMicrotask(t),typeof ResizeObserver<"u"&&(this.resizeObserver=new ResizeObserver(t),this.resizeObserver.observe(e))}disconnectedCallback(){this.resizeObserver?.disconnect(),this.resizeObserver=void 0,this.observedArea=void 0,super.disconnectedCallback()}selectNode(e){this.selectedNodeId=e,this.focusedNodeId=e,this.panToFocusedNode()}focusNode(e){this.focusedNodeId=e,this.panToFocusedNode(),this.updateComplete.then(()=>{this.shadowRoot?.querySelector(`.card[data-node-id="${e}"]`)?.focus()})}panToFocusedNode(){let e=this.layout?.nodes.find(n=>n.id===this.focusedNodeId),t=this.shadowRoot?.querySelector(".canvas-area");if(e&&t){let n={width:t.clientWidth||800,height:t.clientHeight||600};this.viewport=ws(this.viewport,e,n,20)}}renderChip(e){let t=$s(e.text),n=t.icon==="check"?Z():t.icon==="cross"?qe():t.icon==="sync"?pe():t.icon==="clock"?Ve():c;return i`<span class="chip ${e.tone} state-${Ts(e.text)}" title=${e.text}
      >${n}${t.text}</span
    >`}fit(){if(!this.layout)return;let e=this.shadowRoot?.querySelector(".canvas-area"),t={width:e?.clientWidth||800,height:e?.clientHeight||600},n=ys(this.layout.bounds,t,20,1);this.viewport={...n,y:Math.min(n.y,bo)}}zoomBy(e){let t=this.shadowRoot?.querySelector(".canvas-area"),n={x:(t?.clientWidth||800)/2,y:(t?.clientHeight||600)/2};this.viewport=Ft(this.viewport,n,this.viewport.zoom*e)}send(e){this.dispatchEvent(new CustomEvent("escurel-message",{detail:e,bubbles:!0,composed:!0}))}handlePointerDown(e){let t=e.target;t.closest(".card")||t.closest(".toolbar")||t.closest("button")||(this.isPanning=!0,this.panStart={x:e.clientX,y:e.clientY},this.viewportStart={x:this.viewport.x,y:this.viewport.y},e.currentTarget.setPointerCapture(e.pointerId))}handlePointerMove(e){if(!this.isPanning)return;let t=e.clientX-this.panStart.x,n=e.clientY-this.panStart.y;this.viewport={...this.viewport,x:this.viewportStart.x+t,y:this.viewportStart.y+n}}handlePointerUp(e){if(this.isPanning){this.isPanning=!1;try{e.currentTarget.releasePointerCapture(e.pointerId)}catch{}}}handleWheel(e){e.preventDefault();let t=e.currentTarget.getBoundingClientRect(),n={x:e.clientX-t.left,y:e.clientY-t.top},o=e.deltaY<0?1.1:.9;this.viewport=Ft(this.viewport,n,this.viewport.zoom*o)}handleCardKeydown(e,t){if(e.target===e.currentTarget)switch(e.key){case"ArrowRight":{let n=this.focus?.steps[t]?.next;n&&(e.preventDefault(),this.focusNode(n));break}case"ArrowLeft":{let n=this.focus?.steps[t]?.back;n&&(e.preventDefault(),this.focusNode(n));break}case"ArrowUp":{let n=this.focus?.steps[t]?.up;n&&(e.preventDefault(),this.focusNode(n));break}case"ArrowDown":{let n=this.focus?.steps[t]?.down;n&&(e.preventDefault(),this.focusNode(n));break}case"Enter":{e.preventDefault(),this.send({type:"open-node",nodeId:t});break}case" ":{e.preventDefault(),this.selectNode(t),this.send({type:"select-node",nodeId:t});break}case"Escape":{e.preventDefault(),this.shadowRoot?.querySelector(".toolbar button")?.focus();break}case"+":case"=":{e.preventDefault(),this.zoomBy(1.25);break}case"-":case"_":{e.preventDefault(),this.zoomBy(.8);break}case"0":{e.preventDefault(),this.fit();break}}}treeLevel(e){let t=new Map(this.view?.nodes.map(a=>[a.id,a.parent])),n=1,o=new Set;for(let a=t.get(e);a&&!o.has(a);a=t.get(a))o.add(a),n+=1;return n}renderChangesetDetails(e){let t=e.changeset;if(!t||e.emphasis!=="needs-you")return c;let n=Xe(t.at,this.clock()),o=[t.author,n].filter(Boolean).join(" \xB7 "),a=t.drafts.slice(0,4),d=t.drafts.length-a.length;return i`
      ${o?i`<div class="changeset-author" title="${t.at??""}">${o}</div>`:c}
      <div class="draft-list">
        ${a.map(l=>i`<button
              class="draft-entry"
              title="Open ${l.title}"
              @click=${p=>{p.stopPropagation(),this.send({type:"open-node",nodeId:l.id})}}
            >
              ${l.title}
            </button>`)}
        ${d>0?i`<button
                class="draft-more"
                title="Open the whole changeset"
                @click=${l=>{l.stopPropagation(),this.send({type:"open-node",nodeId:e.id})}}
              >
                +${d} more
              </button>`:c}
      </div>
    `}renderScrollbars(){if(!this.layout)return c;let e=As(this.viewport,this.layout.bounds,this.areaSize),t=(o,a)=>{let d=o==="h"?{left:`${a.pos*100}%`,width:`${a.size*100}%`}:{top:`${a.pos*100}%`,height:`${a.size*100}%`};return i`<div
        class="scroll-track ${o}"
        aria-hidden="true"
        @pointerdown=${l=>l.stopPropagation()}
      >
        <div
          class="scroll-thumb ${o}"
          ${L(d)}
          @pointerdown=${l=>this.startThumbDrag(l,o)}
          @pointermove=${l=>this.moveThumbDrag(l)}
          @pointerup=${()=>this.thumbDrag=void 0}
          @pointercancel=${()=>this.thumbDrag=void 0}
        ></div>
      </div>`},n=Es(this.layout,this.viewport,this.areaSize.width);return i`${e.h?t("h",e.h):c}${e.v?t("v",e.v):c}${n>0?i`<div class="edge-fade" aria-hidden="true"></div>
            <button
              class="edge-more"
              title="Show the rest of the thread"
              @pointerdown=${o=>o.stopPropagation()}
              @click=${()=>this.panRight()}
            >
              ${n} more ${n===1?"stage":"stages"} →
            </button>`:c}`}panRight(){if(!this.layout)return;let e=this.areaSize.width||800,t=e-this.layout.bounds.width*this.viewport.zoom;this.viewport={...this.viewport,x:Math.max(t,this.viewport.x-Math.round(e*.8))}}startThumbDrag(e,t){e.stopPropagation(),this.thumbDrag={axis:t,start:t==="h"?e.clientX:e.clientY,origin:t==="h"?this.viewport.x:this.viewport.y},e.currentTarget.setPointerCapture(e.pointerId)}moveThumbDrag(e){let t=this.thumbDrag;if(!t||!this.layout)return;let n=t.axis==="h"?this.areaSize.width:this.areaSize.height,o=(t.axis==="h"?this.layout.bounds.width:this.layout.bounds.height)*this.viewport.zoom;if(n<=0)return;let a=((t.axis==="h"?e.clientX:e.clientY)-t.start)*(o/n),d=Math.min(0,n-o),l=Math.max(d,Math.min(0,t.origin-a));this.viewport=t.axis==="h"?{...this.viewport,x:l}:{...this.viewport,y:l}}renderCard(e,t,n){let o=e.id===this.focusedNodeId,a=e.id===this.selectedNodeId,d=ks(e,this.view?.rootEventId??""),l=e.emphasis==="compact",p=e.needsYou,h=[`${d.label}: ${e.title}${d.qualifier?` (${d.qualifier})`:""}`,e.subtitle,e.state,p?`needs you: ${p.text}`:void 0].filter(Boolean).join(", "),m=l||n?[`${d.label}: ${e.title}${d.qualifier?` (${d.qualifier})`:""}`,e.subtitle,e.state,p?.text,...e.meta].filter(Boolean).join(`
`):c,w=e.subtitle&&e.subtitle!==d.label?e.subtitle:void 0,b=e.children.some($=>this.layout?.nodes.find(K=>K.id===$)?.hidden===!0);return i`
      <div
        class="card type-${d.type} ${l?"compact":""} ${p?"needs-you":""} ${a?"selected":""}"
        data-node-id="${e.id}"
        role="treeitem"
        aria-level="${this.treeLevel(e.id)}"
        aria-selected="${a?"true":"false"}"
        aria-label="${h}"
        title=${m}
        aria-expanded="${e.collapsible?b?"false":"true":c}"
        tabindex="${o?"0":"-1"}"
        ${L({left:`${t.x}px`,top:`${t.y}px`,width:`${t.width}px`,height:`${t.height}px`})}
        @click=${()=>{this.selectNode(e.id),this.send({type:"select-node",nodeId:e.id})}}
        @dblclick=${()=>this.send({type:"open-node",nodeId:e.id})}
        @pointerenter=${()=>this.hoveredNodeId=e.id}
        @pointerleave=${()=>{this.hoveredNodeId===e.id&&(this.hoveredNodeId="")}}
        @keydown=${$=>this.handleCardKeydown($,e.id)}
      >
        <div class="card-header">
          <span class="type-icon">${vs(d.type)}</span>
          <span class="card-title" title="${e.title}">${e.title}</span>
          ${e.collapsible?i`<button
                  class="collapse-toggle"
                  aria-label="Toggle collapse ${e.title}"
                  @click=${$=>{$.stopPropagation(),this.send({type:"toggle-collapse",nodeId:e.id})}}
                >
                  ${b?"\u25B6":"\u25BC"}
                </button>`:c}
        </div>
        ${l?i`<div class="compact-line">
                <span class="type-label">${d.label}</span>
                ${d.qualifier?i`<span class="type-qualifier" title=${d.qualifier}
                        >${d.qualifier}</span
                      >`:c}
                ${e.chips.map($=>this.renderChip($))}
              </div>`:i`<div class="type-line">
                  <span class="type-label">${d.label}</span>
                  ${d.qualifier?i`<span class="type-qualifier" title=${d.qualifier}
                          >${d.qualifier}</span
                        >`:c}
                  ${w?i`<span class="card-subtitle" title="${w}">${w}</span>`:c}
                </div>
                ${p?i`<div class="needs-row">
                        <span class="needs-badge"
                          >${bs()}<span class="needs-text">Needs you</span></span
                        >
                        <span class="needs-reason" title="${p.text}">${p.text}</span>
                      </div>`:c}
                ${this.renderChangesetDetails(e)}
                ${e.meta.length&&!e.changeset?.drafts.length?i`<div class="meta-lines">
                        ${e.meta.slice(0,4).map($=>i`<div class="meta-line">${$}</div>`)}
                      </div>`:c}`}
        ${l?c:i`<div class="card-footer">
                ${e.chips.map($=>this.renderChip($))}
                ${p?.reason==="approve-plan"?i`<div class="gate-actions">
                        <button
                          class="approve-btn"
                          @click=${$=>{$.stopPropagation(),this.send({type:"run-control",action:"approve",runId:e.id})}}
                        >
                          Approve plan
                        </button>
                      </div>`:p?.reason==="failed"?i`<div class="gate-actions">
                          <button
                            class="retry-btn"
                            @click=${$=>{$.stopPropagation(),this.send({type:"run-control",action:"retry",runId:e.id})}}
                          >
                            Retry
                          </button>
                        </div>`:c}
                ${e.gate?i`<div class="gate-actions">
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
                        ${e.kind==="changeset"?i`<button
                                class="review-btn"
                                @click=${$=>{$.stopPropagation(),this.send({type:"open-node",nodeId:e.id})}}
                              >
                                Review changes
                              </button>`:c}
                        ${e.gate.disabledReason?i`<span class="gate-reason">${e.gate.disabledReason}</span>`:c}
                      </div>`:c}
              </div>`}
      </div>
    `}render(){if(this.error)return i`
        <div class="status-message error" role="alert">
          <span>${this.error.message}</span>
          ${this.error.canReconnect?i`<button class="reconnect" @click=${()=>this.send({type:"refresh"})}>
                  Reconnect
                </button>`:i`<span class="muted">Close this panel and open the thread again.</span>`}
        </div>
      `;if(!this.view||!this.layout||!this.focus)return i`<div class="status-message" role="status">Loading thread…</div>`;if(this.view.nodes.length===0)return i`<div class="status-message empty" role="status">No events in this thread.</div>`;let e=_s(this.viewport.zoom),t=new Map(this.view.nodes.map(o=>[o.id,o])),n=this.layout.nodes.filter(o=>!o.hidden);return i`
      <div class="toolbar" role="group" aria-label="Thread canvas controls">
        <button aria-label="Zoom out" @click=${()=>this.zoomBy(.8)}>−</button>
        <span class="zoom-level" aria-live="polite">${Math.round(this.viewport.zoom*100)}%</span>
        ${e?i`<span class="zoom-hint" title="Zoomed out: cards show icon, type, title and state, without their details. Zoom in to 85% for the details.">overview</span>`:c}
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
          ${L({"--zoom":String(this.viewport.zoom)})}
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
              ${L({transform:`translateX(${this.viewport.x}px)`})}
            >
              ${this.layout.columnHeaders.map(o=>i`<div
                    class="column-header"
                    role="heading"
                    aria-level="2"
                    aria-label=${o.label}
                    ${L({left:`${o.x*this.viewport.zoom}px`})}
                  >
                    ${e?o.label.split("\xB7")[0].trim():o.label}
                  </div>`)}
            </div>
          </div>

          <div
            class="transformed-viewport"
            ${L({transform:`translate(${this.viewport.x}px, ${this.viewport.y}px) scale(${this.viewport.zoom})`})}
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
              ${this.layout.wires.map(o=>{let a=o.from===this.selectedNodeId||o.to===this.selectedNodeId||o.from===this.hoveredNodeId||o.to===this.hoveredNodeId;return C`<path
                  d="${o.path}"
                  class="wire ${o.style} ${a?"emphasised":""}"
                  marker-end="url(#${a?"wire-head-emphasised":"wire-head"})"
                />`})}
            </svg>

            ${this.layout.lanes.filter(o=>o.index>0).map(o=>i`
                  <div
                    class="lane-divider"
                    aria-hidden="true"
                    ${L({top:`${o.y-6}px`,width:`${this.layout.bounds.width}px`})}
                  ></div>
                  <div
                    class="lane-caption"
                    aria-hidden="true"
                    ${L({top:`${o.y-24}px`,left:`${32}px`})}
                  >
                    follow-up${o.title?i` · ${o.title}`:c}
                  </div>
                `)}
            ${n.map(o=>{let a=t.get(o.id);return a?this.renderCard(a,o,e):c})}
          </div>
          ${this.renderScrollbars()}
        </div>
      </div>
    `}};u([v({attribute:!1})],P.prototype,"view",2),u([v({attribute:!1})],P.prototype,"layout",2),u([v({attribute:!1})],P.prototype,"focus",2),u([v({attribute:!1})],P.prototype,"error",2),u([v({attribute:!1})],P.prototype,"clock",2),u([g()],P.prototype,"focusedNodeId",2),u([g()],P.prototype,"selectedNodeId",2),u([g()],P.prototype,"hoveredNodeId",2),u([g()],P.prototype,"viewport",2),u([g()],P.prototype,"isPanning",2),u([g()],P.prototype,"areaSize",2);customElements.get("escurel-thread-canvas")||customElements.define("escurel-thread-canvas",P);var Nt=class extends x{constructor(){super(...arguments);this.onWikilink=e=>{e.stopPropagation(),this.emit({type:"open-wikilink",wikilink:e.detail})}}static{this.properties={state:{attribute:!1}}}static{this.styles=[T,ue,y`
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
    `]}emit(e){this.dispatchEvent(new CustomEvent("escurel-message",{detail:e,bubbles:!0,composed:!0}))}connectedCallback(){super.connectedCallback(),this.addEventListener("escurel-wikilink",this.onWikilink)}disconnectedCallback(){this.removeEventListener("escurel-wikilink",this.onWikilink),super.disconnectedCallback()}send(e){let t=e.querySelector("textarea"),n=t.value.trim();!n||!this.state?.canSend||(this.emit({type:"send",text:n}),t.value="")}onKeydown(e){e.key!=="Enter"||e.shiftKey||e.isComposing||(e.preventDefault(),this.send(e.currentTarget.form))}row(e){switch(e.kind){case"user":return i`<div class="msg user" role="article" aria-label="Your question">
          <div class="who">You</div>
          <div class="text">${e.text}</div>
        </div>`;case"assistant":{let t=e.status==="failed"?"Failed":e.status==="cancelled"?"Stopped":"";return i`<div
          class="msg assistant ${e.status}"
          role="article"
          aria-label=${t?`Answer (${t.toLowerCase()})`:"Answer"}
        >
          <div class="who">
            Escurel${t?i` · <span class="state-word">${t}</span>`:c}
          </div>
          <div class="text md">${O(e.text)}</div>
          ${e.runId||e.drafts.length?this.rowActions(e):c}
        </div>`}case"pending":return i`<div class="pending" role="status" aria-busy="true">${e.text}</div>`;case"notice":return i`<div class="notice" role="status">${e.text}</div>`}}rowActions(e){return i`<div class="row-actions">
      ${e.drafts.map((t,n)=>i`<button
            type="button"
            class="review"
            title="Open the proposed change to approve or discard it"
            @click=${()=>this.emit({type:"review-draft",key:e.key,index:n})}
          >
            Review change ${n+1}
          </button>`)}
      ${e.runId?i`<button
              type="button"
              class="show-run"
              @click=${()=>this.emit({type:"show-run",key:e.key})}
            >
              Show how I got this
            </button>`:c}
    </div>`}render(){let e=this.state;return e?e.status!=="ready"?i`<div class="status" role="status">${e.message??""}</div>`:i`
      <header>
        <span class="title">${e.current?.title??"New chat"}</span>
        <button type="button" class="new" @click=${()=>this.emit({type:"new-chat"})}>
          New chat
        </button>
      </header>
      ${e.recent.length?i`<details class="recent">
              <summary>Recent</summary>
              <ul>
                ${e.recent.map(t=>i`<li>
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
        ${e.rows.length?e.rows.map(t=>this.row(t)):i`<p class="empty">Ask a question about what this knowledge base knows.</p>`}
      </div>
      ${e.focus.length?i`<div class="focus" role="group" aria-label="Focus for the next question">
              ${e.focus.map(t=>i`<span class="chip"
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
    `:i`<div class="status" role="status">Loading…</div>`}};customElements.define("escurel-chat",Nt);var xo=`---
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
`,Ot=50;function yo(s){let r=/^---\r?\n([\s\S]*?)\r?\n---\r?\n?([\s\S]*)$/.exec(s);if(!r)return{entries:[],body:s};let e=r[1]??"",t=r[2]??"",n=[];for(let o of e.split(/\r?\n/)){let a=o.trim();if(!a||a.startsWith("#"))continue;let d=a.indexOf(":");d<=0||n.push({key:a.slice(0,d).trim(),value:a.slice(d+1).trim().replace(/^["']|["']$/g,"")})}return{entries:n,body:t}}function wo(s){let r=new Set,e=[],t=n=>{for(let o of n)if(o.t==="wikilink")r.add(`[[${o.target}]]`);else if(o.t==="link"){let a=o.c.map(d=>"v"in d?d.v:"").join("");je(a,o.href)&&e.push(`Link label "${a}" differs from destination host ${_e(o.href)}`)}else"c"in o&&Array.isArray(o.c)&&t(o.c)};for(let n of Qe(s))if("c"in n&&Array.isArray(n.c))if(n.t==="quote")for(let o of n.c)"c"in o&&Array.isArray(o.c)&&t(o.c);else t(n.c);else if(n.t==="ul"||n.t==="ol")for(let o of n.items)t(o);else n.t==="table"&&(n.head.forEach(t),n.rows.forEach(o=>o.forEach(t)));return{wikilinks:[...r],linkWarnings:e}}function ko(s){return Number.isFinite(s)?new Date(s).toISOString().replace(".000Z","Z"):"unknown"}function $o(){let s=Date.now();return{since:new Date(s-30*864e5).toISOString(),until:new Date(s).toISOString()}}var _=class extends x{constructor(){super(...arguments);this.activeTab="markdown";this.markdownSource=xo;this.initialQueryRef="sop-forecast";this.loading=!1;this.resolvedLinks={};this.tools=[];this.agents=[];this.runtimes=[];this.credentials=[];this.endpoints=[];this.endpointProbes=[];this.bindingProbes=[];this.packs=[];this.queryRef="sop-forecast";this.queryParamsText="{}";this.probingEndpoints=!1;this.probingBindings=!1;this.runningQuery=!1;this.webhookConfigured=!1;this.webhookDeliveries=[];this.loadedTabs=new Set}static{this.styles=[T,ue,y`
      :host {
        display: flex;
        flex-direction: column;
        height: 100%;
        min-height: 0;
        container-type: inline-size;
        background: var(--vscode-editor-background);
        color: var(--vscode-foreground);
        font-family: var(--vscode-font-family);
        font-size: var(--vscode-font-size);
      }

      header.shell-header {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        padding: 10px 14px;
        background: var(--vscode-sideBar-background);
        border-bottom: 1px solid var(--escurel-border);
      }

      .brand {
        display: flex;
        align-items: center;
        gap: 8px;
        font-weight: 600;
      }

      .meta {
        display: flex;
        align-items: center;
        gap: 6px;
        color: var(--escurel-muted);
        font-size: 0.9em;
      }

      nav.tabs {
        display: flex;
        flex-wrap: wrap;
        gap: 4px;
        padding: 6px 14px;
        background: var(--vscode-sideBar-background);
        border-bottom: 1px solid var(--escurel-border);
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
        min-height: 0;
        overflow: auto;
        padding: 14px;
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
    `]}updated(e){e.has("initialQueryRef")&&this.initialQueryRef&&this.queryRef!==this.initialQueryRef&&(this.queryRef=this.initialQueryRef),e.has("transport")&&this.transport?(this.loadedTabs.clear(),queueMicrotask(()=>void this.bootstrap())):e.has("activeTab")&&this.transport&&queueMicrotask(()=>void this.loadTab(this.activeTab))}async bootstrap(){if(this.transport){this.loading=!0,this.error=void 0;try{this.caps=await pr(this.transport),await this.loadTab(this.activeTab)}catch(e){this.error=e instanceof Error?e.message:String(e)}finally{this.loading=!1}}}async loadTab(e,t=!1){if(this.transport&&!(!t&&this.loadedTabs.has(e))){this.error=void 0;try{if(e==="tools")this.tools=this.transport.listToolDescriptors?await this.transport.listToolDescriptors():(await this.transport.listTools()).map(n=>({name:n})),this.loadedTabs.add(e);else if(e==="agents"&&this.caps?.hasAgents){if(this.agents=this.transport.listAgents?await this.transport.listAgents():[],this.caps.isAdmin&&this.transport.usageReport)try{this.agentUsage=await this.transport.usageReport({group_by:["agent"],...$o()}),this.agentUsageNotice=void 0}catch(n){this.agentUsage=void 0,this.agentUsageNotice=n instanceof Error?n.message:"Run metrics require admin access."}else this.agentUsage=void 0,this.agentUsageNotice="30d run and cost metrics require an admin sign-in.";this.loadedTabs.add(e)}else if(e==="runtimes"&&this.caps?.hasRuntimes){let n=this.transport.listRuntimes?await this.transport.listRuntimes():{runtimes:[]};this.runtimes=n.runtimes??[],this.loadedTabs.add(e)}else if(e==="backends"&&this.caps?.hasBackends){let[n,o,a]=await Promise.all([this.transport.listCredentials?.().catch(()=>({credentials:[]})),this.transport.listEndpoints?.().catch(()=>({endpoints:[]})),this.transport.listPacks?.().catch(()=>({packs:[]}))]);this.credentials=n?.credentials??[],this.endpoints=o?.endpoints??[],this.packs=a?.packs??[],this.loadedTabs.add(e)}else if(e==="webhooks"&&this.caps?.hasWebhooks){let n=await this.transport.listWebhookDeliveries?.(100);this.webhookConfigured=!!n?.configured,this.webhookDeliveries=n?.deliveries??[],this.loadedTabs.add(e)}}catch(n){this.error=n instanceof Error?n.message:String(n)}}}selectTab(e){this.activeTab=e}async validateWikilinks(e){if(!this.transport||!e.length)return;let t={...this.resolvedLinks};await Promise.all(e.map(async n=>{try{let o=await this.transport.resolve(n);t[n]=o.exists?"valid":"missing"}catch{t[n]="unchecked"}})),this.resolvedLinks=t}async runEndpointProbe(){if(this.transport?.validateEndpoints){this.probingEndpoints=!0;try{let e=await this.transport.validateEndpoints();this.endpointProbes=e.endpoints??[]}catch(e){this.error=e instanceof Error?e.message:String(e)}finally{this.probingEndpoints=!1}}}async runBindingProbe(){if(this.transport?.validateBindings){this.probingBindings=!0;try{let e=await this.transport.validateBindings();this.bindingProbes=e.bindings??[]}catch(e){this.error=e instanceof Error?e.message:String(e)}finally{this.probingBindings=!1}}}async runQueryInstance(){if(this.transport?.queryInstance){this.runningQuery=!0,this.queryError=void 0;try{let e=this.queryParamsText.trim()?JSON.parse(this.queryParamsText):{};if(!e||typeof e!="object"||Array.isArray(e))throw new Error("Parameters must be a JSON object.");let t={};for(let[n,o]of Object.entries(e))typeof o=="string"||typeof o=="number"||typeof o=="boolean"?t[n]=o:t[n]=JSON.stringify(o);this.queryResult=await this.transport.queryInstance({ref:this.queryRef.trim(),params:t})}catch(e){this.queryError=e instanceof Error?e.message:String(e)}finally{this.runningQuery=!1}}}visibleTabs(){let e=[{id:"markdown",label:"Markdown"},{id:"tools",label:"Tools"}];return this.caps?.hasAgents&&e.push({id:"agents",label:"Agents"}),this.caps?.hasRuntimes&&e.push({id:"runtimes",label:"Runtimes"}),this.caps?.hasBackends&&e.push({id:"backends",label:"Backends & Packs"}),this.caps?.hasWebhooks&&e.push({id:"webhooks",label:"Webhooks & Shadow"}),e}renderMarkdownTab(){let{entries:e,body:t}=yo(this.markdownSource),{wikilinks:n,linkWarnings:o}=wo(t);return i`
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
            .value=${this.markdownSource}
            @input=${a=>{this.markdownSource=a.target.value}}
          ></textarea>
        </div>
        <div>
          <div class="card">
            <h3>Frontmatter (${e.length})</h3>
            ${e.length?i`<dl class="kv-list">
                  ${e.map(a=>i`<dt>${a.key}</dt><dd>${a.value}</dd>`)}
                </dl>`:i`<div class="muted">No frontmatter block detected.</div>`}
          </div>
          <div class="card">
            <h3>Wikilinks (${n.length})</h3>
            ${n.length?i`<div class="badge-row">
                  ${n.map(a=>{let d=this.resolvedLinks[a]??"unchecked";return i`<span class="badge mono ${d==="valid"?"ok":d==="missing"?"bad":""}">${a} · ${d}</span>`})}
                </div>`:i`<div class="muted">No wikilinks found.</div>`}
            ${o.map(a=>i`<div class="error-box">${a}</div>`)}
          </div>
          <div class="card">
            <h3>Preview</h3>
            <div class="preview-box md">${O(t)}</div>
          </div>
        </div>
      </div>
    `}renderToolsTab(){let e=this.tools.filter(o=>(o.scope??"agent")!=="admin"),t=this.tools.filter(o=>o.scope==="admin"),n=(o,a)=>i`
      <div class="card">
        <h2>
          <span>${o}</span>
          <span class="badge">${a.length}</span>
        </h2>
        ${a.length?i`<div class="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th>Tool</th>
                    <th>Safety Badges</th>
                    <th>Description</th>
                  </tr>
                </thead>
                <tbody>
                  ${a.map(d=>i`
                    <tr>
                      <td class="mono">${d.name}</td>
                      <td>
                        <div class="badge-row">
                          <span class="badge ${d.scope==="admin"?"admin":"accent"}"
                            >${d.scope??"agent"}</span
                          >
                          ${d.annotations?.readOnlyHint?i`<span class="badge ok">read-only</span>`:c}
                          ${d.annotations?.destructiveHint?i`<span class="badge bad">destructive</span>`:c}
                          ${d.annotations?.idempotentHint?i`<span class="badge">idempotent</span>`:c}
                          ${d._meta?.ui?.resourceUri?i`<span class="badge accent">mcp-app</span>`:c}
                        </div>
                      </td>
                      <td class="muted">${d.description??""}</td>
                    </tr>
                  `)}
                </tbody>
              </table>
            </div>`:i`<div class="muted">None exposed for this token.</div>`}
      </div>
    `;return i`
      ${n("Agent Scope Tools",e)}
      ${t.length?n("Admin Scope Tools",t):c}
    `}renderAgentsTab(){let e=new Map((this.agentUsage?.rows??[]).map(t=>[t.group.agent??"",t]));return i`
      <div class="card">
        <h2>
          <span>Agent Profiles</span>
          <span class="badge">${this.agents.length}</span>
        </h2>
        ${this.agentUsageNotice?i`<p class="muted">${this.agentUsageNotice}</p>`:c}
        ${this.agents.length?i`<div class="table-wrap">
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
                  ${this.agents.map(t=>{let n=String(t.frontmatter.id??t.page_id),o=String(t.frontmatter.harness??"default"),a=String(t.frontmatter.model??""),d=Array.isArray(t.frontmatter.skills)?t.frontmatter.skills.map(String).join(", "):"",l=e.get(`agent:${n}`);return i`
                      <tr>
                        <td class="mono">${n}</td>
                        <td>${[o,a].filter(Boolean).join(" \xB7 ")}</td>
                        <td class="mono">${d}</td>
                        <td>${l?`${l.runs} runs`:"\u2014"}</td>
                        <td>${l?`$${l.cost_usd.toFixed(2)}`:"\u2014"}</td>
                      </tr>
                    `})}
                </tbody>
              </table>
            </div>`:i`<div class="empty">No agent profiles configured.</div>`}
      </div>
    `}renderRuntimesTab(){return i`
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
        ${this.runtimes.length?i`<div class="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th>Runner</th>
                    <th>Status</th>
                    <th>Harnesses</th>
                    <th>Labels</th>
                    <th>Active Runs</th>
                    ${this.caps?.isAdmin?i`<th>Version</th>`:c}
                  </tr>
                </thead>
                <tbody>
                  ${this.runtimes.map(e=>{let t=e.status==="online"?"ok":e.status==="stale"?"warn":"bad";return i`
                      <tr>
                        <td class="mono">${e.runner_id}</td>
                        <td><span class="badge ${t}">${e.status}</span></td>
                        <td>
                          <div class="badge-row">
                            ${e.harnesses.map(n=>i`<span class="badge ${n.available===!1?"bad":""}"
                                >${n.name}${n.version?` ${n.version}`:""}${n.available===!1?" (unavailable)":""}</span
                              >`)}
                          </div>
                        </td>
                        <td class="mono">${e.labels.join(", ")}</td>
                        <td>${e.live_runs}${e.max_concurrent?` / ${e.max_concurrent}`:""}</td>
                        ${this.caps?.isAdmin?i`<td class="mono">${e.version??"\u2014"}</td>`:c}
                      </tr>
                    `})}
                </tbody>
              </table>
            </div>`:i`<div class="empty">No runtimes reporting yet.</div>`}
      </div>
    `}renderBackendsTab(){let e=new Map(this.endpointProbes.map(a=>[a.name,a])),t=this.queryResult?.rows??[],n=t.slice(0,Ot),o=this.queryResult?.schema?.map(a=>a.name)??(n[0]?Object.keys(n[0]):[]);return i`
      <div class="grid-two">
        <div class="card">
          <h3>
            <span>Credentials (names only)</span>
            <span class="badge admin">admin</span>
          </h3>
          ${this.credentials.length?i`<table>
                <thead><tr><th>Name</th><th>Connector</th><th>Created By</th></tr></thead>
                <tbody>
                  ${this.credentials.map(a=>i`<tr>
                      <td class="mono">${a.name}</td>
                      <td><span class="badge">${a.connector}</span></td>
                      <td class="muted">${a.created_by??"\u2014"}</td>
                    </tr>`)}
                </tbody>
              </table>`:i`<div class="muted">No credentials registered.</div>`}
        </div>

        <div class="card">
          <h3>
            <span>Subscribed Skill Packs</span>
            <span class="badge">${this.packs.length}</span>
          </h3>
          ${this.packs.length?i`<table>
                <thead><tr><th>Pack</th><th>Version</th><th>Hash</th></tr></thead>
                <tbody>
                  ${this.packs.map(a=>i`<tr>
                      <td class="mono">${a.pack_id}</td>
                      <td>${a.version}</td>
                      <td class="mono muted">${a.content_hash??"\u2014"}</td>
                    </tr>`)}
                </tbody>
              </table>`:i`<div class="muted">No packs subscribed.</div>`}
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
        ${this.endpoints.length?i`<div class="table-wrap">
              <table>
                <thead><tr><th>Name</th><th>Kind</th><th>Base URL</th><th>Auth</th><th>Probe</th></tr></thead>
                <tbody>
                  ${this.endpoints.map(a=>{let d=e.get(a.name);return i`<tr>
                      <td class="mono">${a.name}</td>
                      <td><span class="badge">${a.kind}</span></td>
                      <td class="mono">${a.base_url}</td>
                      <td>${a.auth_scheme}${a.secret_kind?` (${a.secret_kind})`:""}</td>
                      <td>
                        ${d?i`<span class="badge ${d.status==="ok"?"ok":"bad"}"
                              >${d.status}${d.detail?` \xB7 ${d.detail}`:""}</span
                            >`:i`<span class="muted">not probed</span>`}
                      </td>
                    </tr>`})}
                </tbody>
              </table>
            </div>`:i`<div class="muted">No remote endpoints registered.</div>`}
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
        ${this.bindingProbes.length?i`<div class="table-wrap">
              <table>
                <thead><tr><th>Page</th><th>View</th><th>Status</th><th>Detail</th></tr></thead>
                <tbody>
                  ${this.bindingProbes.map(a=>i`<tr>
                      <td class="mono">${a.page_id}</td>
                      <td class="mono">${a.view}</td>
                      <td><span class="badge ${a.status==="ok"?"ok":"warn"}">${a.status}</span></td>
                      <td class="muted">${a.detail??""}</td>
                    </tr>`)}
                </tbody>
              </table>
            </div>`:i`<div class="muted">Click "Validate bindings" to check SQL view schema health.</div>`}
      </div>

      <div class="card">
        <h3><span>Query Instance Runner</span><span class="badge">max ${Ot} rows</span></h3>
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
        ${this.queryError?i`<div class="error-box">${this.queryError}</div>`:c}
        ${this.queryResult?i`<div class="table-wrap">
              <table>
                <thead>
                  <tr>
                    ${o.map(a=>i`<th class="mono">${a}</th>`)}
                  </tr>
                </thead>
                <tbody>
                  ${n.map(a=>i`<tr>
                      ${o.map(d=>i`<td class="mono">${String(a[d]??"")}</td>`)}
                    </tr>`)}
                </tbody>
              </table>
              ${t.length>Ot||this.queryResult.truncated?i`<div class="muted">
                    Showing ${n.length} of ${t.length} rows (truncated for display).
                  </div>`:c}
            </div>`:c}
      </div>
    `}renderWebhooksTab(){return i`
      <div class="card">
        <h2>
          <span>Outbound Webhook Deliveries</span>
          <span class="badge ${this.webhookConfigured?"ok":"warn"}"
            >${this.webhookConfigured?"configured":"not configured"}</span
          >
        </h2>
        ${this.webhookDeliveries.length?i`<div class="table-wrap">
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
                  ${this.webhookDeliveries.map(e=>i`<tr>
                      <td class="mono">${e.event_id}</td>
                      <td class="mono muted">${ko(e.at_ms)}</td>
                      <td><span class="badge ${e.ok?"ok":"bad"}">${e.ok?"ok":"failed"}</span></td>
                      <td class="mono">${e.http_status??"\u2014"}</td>
                      <td class="muted">${e.error??""}</td>
                    </tr>`)}
                </tbody>
              </table>
            </div>`:i`<div class="empty">No webhook deliveries recorded yet.</div>`}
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
    `}render(){let e=this.visibleTabs(),t=e.some(n=>n.id===this.activeTab)?this.activeTab:"markdown";return i`
      <header class="shell-header">
        <div class="brand">
          <span>Escurel Inspector</span>
          ${this.caps?.isAdmin?i`<span class="badge admin">admin</span>`:i`<span class="badge">solo</span>`}
        </div>
        <div class="meta">
          <span class="mono">${this.caps?.subject??"offline"}</span>
          ${this.caps?.tenant?i`<span>· ${this.caps.tenant}</span>`:c}
        </div>
      </header>
      <nav class="tabs" role="tablist" aria-label="Inspector views">
        ${e.map(n=>i`<button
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
        ${this.error?i`<div class="error-box">${this.error}</div>`:c}
        ${this.loading&&!this.caps?i`<div class="empty">Loading capabilities…</div>`:t==="markdown"?this.renderMarkdownTab():t==="tools"?this.renderToolsTab():t==="agents"?this.renderAgentsTab():t==="runtimes"?this.renderRuntimesTab():t==="backends"?this.renderBackendsTab():this.renderWebhooksTab()}
      </main>
    `}};u([v({attribute:!1})],_.prototype,"transport",2),u([v({type:String})],_.prototype,"activeTab",2),u([v({type:String})],_.prototype,"markdownSource",2),u([v({type:String})],_.prototype,"initialQueryRef",2),u([g()],_.prototype,"caps",2),u([g()],_.prototype,"loading",2),u([g()],_.prototype,"error",2),u([g()],_.prototype,"resolvedLinks",2),u([g()],_.prototype,"tools",2),u([g()],_.prototype,"agents",2),u([g()],_.prototype,"agentUsage",2),u([g()],_.prototype,"agentUsageNotice",2),u([g()],_.prototype,"runtimes",2),u([g()],_.prototype,"credentials",2),u([g()],_.prototype,"endpoints",2),u([g()],_.prototype,"endpointProbes",2),u([g()],_.prototype,"bindingProbes",2),u([g()],_.prototype,"packs",2),u([g()],_.prototype,"queryRef",2),u([g()],_.prototype,"queryParamsText",2),u([g()],_.prototype,"queryResult",2),u([g()],_.prototype,"queryError",2),u([g()],_.prototype,"probingEndpoints",2),u([g()],_.prototype,"probingBindings",2),u([g()],_.prototype,"runningQuery",2),u([g()],_.prototype,"webhookConfigured",2),u([g()],_.prototype,"webhookDeliveries",2);customElements.get("escurel-inspector-shell")||customElements.define("escurel-inspector-shell",_);var To=new Set(["tool_call","tool_result","message","error","command"]);function _o(s){return typeof s=="string"&&To.has(s)?s:"message"}function Ro(s){let r=atob(s),e=Uint8Array.from(r,t=>t.charCodeAt(0));return new TextDecoder("utf-8").decode(e)}function So(s){let r=s.split(/\r?\n/).filter(t=>t.trim().length>0),e;return r.map((t,n)=>{let o={};try{let h=JSON.parse(t);h&&typeof h=="object"&&!Array.isArray(h)&&(o=h)}catch{return{i:n,kind:"message",attempt:1,summary:t.slice(0,200)}}let a=typeof o.at_ms=="number"?o.at_ms:void 0;a!==void 0&&e===void 0&&(e=a);let d=a!==void 0&&e!==void 0?Math.max(0,a-e):void 0,l=typeof o.name=="string"?o.name:typeof o.tool=="string"?o.tool:void 0,p=typeof o.summary=="string"?o.summary:typeof o.text=="string"?o.text:t.slice(0,200);return{i:n,kind:_o(o.kind),attempt:typeof o.attempt=="number"&&o.attempt>=1?o.attempt:1,...l?{name:l}:{},...typeof o.digest=="string"?{digest:o.digest}:{},summary:p,...d!==void 0?{offsetMs:d}:{}}})}function Ao(s){return s.map(r=>({seq:r.seq,tool:r.tool,status:r.status,errorCode:r.error_code,durationMs:r.duration_ms,bytes:{request:r.request_bytes,response:r.response_bytes},at:r.at,...r.args_summary?{argsSummary:r.args_summary}:{},...r.result_summary?{resultSummary:r.result_summary}:{},...r.output?{output:r.output}:{}}))}function Eo(s){let r=new Set,e=[];for(let t of s){let n=typeof t.run_id=="string"&&t.run_id.trim()?t.run_id.trim():void 0;!n||r.has(n)||(r.add(n),e.push({runId:n,title:t.title||n,status:t.status||"unknown",...t.at?{at:t.at}:{}}))}return e}function zt(s,r){return r==="failed"||r==="dead_letter"||r==="error"?"failed":s==="run"?"run":s==="event"?"event":"neutral"}function Co(s,r,e,t,n){let o=r.find(m=>m.title==="run-started")??r[0],a=r.find(m=>m.title==="run-finished"),d=e.find(m=>m.id===s&&m.type==="run"),l=typeof d?.skill=="string"?d.skill:o?.label_skill,p=typeof d?.at=="string"?d.at:void 0,h=d?.state??a?.status??o?.status??"unknown";return{runId:s,...l?{skill:l}:{},status:h,tone:zt("run",h),...o?.at??p?{startedAt:o?.at??p}:{},...a?.at?{finishedAt:a.at}:{},attempts:[],plan:[],calls:t,nextAfter:n,controls:[],injections:[]}}function Io(s){return s==="run"?"run":s==="changeset"?"changeset":s==="draft"?"draft":"event"}function Mo(s,r,e){return s==="run"?{open:"run",runId:r.id}:s==="draft"?{open:"review",draftId:r.id}:s==="changeset"?{open:"review",changesetId:r.id}:{open:"thread",rootEventId:e}}function Po(s,r){let e=new Map;for(let f of r)e.set(f.id,f);let t=new Map;for(let f of r){let R=f.parent&&e.has(f.parent)?f.parent:null;if(R){let S=t.get(R)??[];S.push(f.id),t.set(R,S)}}let n=new Map,o=(f,R=new Set)=>{if(n.has(f))return n.get(f);if(R.has(f))return 0;R.add(f);let S=e.get(f)?.parent,E=S&&e.has(S)?o(S,R)+1:0;return n.set(f,E),E},a=r.map(f=>{let R=Io(f.type),S=f.parent&&e.has(f.parent)?f.parent:null,E=t.get(f.id)??[],M=typeof f.skill=="string"?f.skill:void 0,D=typeof f.at=="string"?f.at:void 0,Q=typeof f.title=="string"&&f.title.trim()?f.title:f.id,W=[];return M&&W.push(M),D&&W.push(D),{id:f.id,kind:R,parent:S,children:E,state:f.state??null,tone:zt(R,f.state??null),title:Q,meta:W,chips:f.state?[{text:f.state,tone:zt(R,f.state)}]:[],target:Mo(R,f,s),collapsible:E.length>0}}),d=new Map;for(let f of a){let R=o(f.id),S=d.get(R)??[];S.push(f),d.set(R,S)}let l=[...d.keys()].sort((f,R)=>f-R),p=220,h=48,m=96,w=24,b=32,$=48,B=[],K=new Map,st=[],Se=$+m;for(let f of l){let R=d.get(f)??[],S=b+f*(p+h),E=f===0?"Event":f===1?"Run":`Step ${f}`;st.push({label:E,x:S}),R.forEach((M,D)=>{let Q=$+D*(m+w),W={id:M.id,column:f,x:S,y:Q,width:p,height:m,hidden:!1};B.push(W),K.set(M.id,W),Q+m>Se&&(Se=Q+m)})}let Dt=[];for(let f of a){if(!f.parent)continue;let R=K.get(f.parent),S=K.get(f.id);if(!R||!S)continue;let E=R.x+R.width,M=R.y+R.height/2,D=S.x,Q=S.y+S.height/2,W=(E+D)/2;Dt.push({from:R.id,to:S.id,path:`M ${E} ${M} C ${W} ${M}, ${W} ${Q}, ${D} ${Q}`,style:f.kind==="draft"?"promoted":"solid"})}let Wt={};for(let f of a){let R=o(f.id),S=d.get(R)??[],E=S.findIndex(D=>D.id===f.id),M={};f.parent&&(M.back=f.parent),f.children[0]&&(M.next=f.children[0]),E>0&&S[E-1]&&(M.up=S[E-1].id),E>=0&&E+1<S.length&&S[E+1]&&(M.down=S[E+1].id),Wt[f.id]=M}let Cs=Math.max(420,b*2+l.length*p+Math.max(0,l.length-1)*h),Is=B[0]?.id??s,Ms={rootEventId:s,nodes:a,columns:st.map(f=>f.label),loadingMore:!1},Ps={nodes:B,wires:Dt,bounds:{width:Cs,height:Math.max(220,Se+32)},columnHeaders:st,lanes:[{index:0,y:$,height:Math.max(m,Se-$)}]};return{view:Ms,layout:Ps,focus:{first:Is,steps:Wt}}}var I=class extends x{constructor(){super(...arguments);this.initialRunId="";this.recentRuns=[];this.subTab="detail";this.loading=!1;this.discovered=!1;this.runIdInput=""}static{this.styles=[T,y`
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
    `]}willUpdate(e){e.has("initialRunId")&&this.initialRunId&&this.runIdInput!==this.initialRunId&&(this.runIdInput=this.initialRunId)}updated(e){this.transport&&(e.has("transport")||e.has("initialRunId"))&&(this.initialRunId?queueMicrotask(()=>void this.loadRun(this.initialRunId)):e.has("transport")&&queueMicrotask(()=>void this.discoverRuns()))}async discoverRuns(){if(this.transport){this.loading=!0,this.error=void 0;try{let e=[];this.transport.listEvents&&(e=(await this.transport.listEvents({label_skill:"escurel:run",newest_first:!0,limit:25}).catch(()=>({events:[],has_more:!1}))).events??[]),!e.length&&this.transport.listInbox&&(e=(await this.transport.listInbox({limit:25}).catch(()=>({events:[],has_more:!1}))).events??[]),this.recentRuns=Eo(e),this.discovered=!0;let t=this.recentRuns[0]?.runId;t?(this.runIdInput=t,await this.loadRun(t)):(this.runView=void 0,this.threadView=void 0,this.threadLayout=void 0,this.threadFocus=void 0,this.transcript=void 0,this.cachedTranscript=void 0)}catch(e){this.error=e instanceof Error?e.message:String(e),this.discovered=!0}finally{this.loading=!1}}}async fetchTranscriptState(e){if(!this.transport?.fetchRunTranscript)return{status:"absent",message:"Transcripts are not exposed by this server."};try{let t=await this.transport.fetchRunTranscript(e);if(t?.blob?.bytes_base64){let n=Ro(t.blob.bytes_base64);return{status:"ready",records:So(n)}}return{status:"absent",message:"No transcript stored for this run."}}catch(t){let n=t instanceof Error?t.message:String(t);return n.includes("transcript_absent")?{status:"absent",message:"No transcript stored for this run."}:n.includes("transcript_expired")?{status:"expired",message:"This run transcript is past its retention window."}:n.includes("run_not_found")?{status:"not-found",message:"Transcript unavailable for this run."}:{status:"error",message:n}}}async loadRun(e){if(!(!this.transport||!e.trim())){this.loading=!0,this.error=void 0,this.runIdInput=e,this.cachedTranscript=void 0;try{let t=await this.transport.listEvents?.({run_id:e})??{events:[],has_more:!1},n=t.events.find(p=>p.root_event_id)?.root_event_id??t.events[0]?.event_id,o=n&&this.transport.listLineage?await this.transport.listLineage({root_event_id:n}).catch(()=>({root_event_id:n,nodes:[]})):{root_event_id:n??e,nodes:[]},a=this.transport.getRunToolCalls?await this.transport.getRunToolCalls({run_id:e,limit:100}).catch(()=>({calls:[],next_after:null})):{calls:[],next_after:null},d=Ao(a.calls??[]);if(this.runView=Co(e,t.events,o.nodes??[],d,a.next_after??null),n&&(o.nodes??[]).length){let p=Po(n,o.nodes);this.threadView=p.view,this.threadLayout=p.layout,this.threadFocus=p.focus}else this.threadView=void 0,this.threadLayout=void 0,this.threadFocus=void 0;let l=await this.fetchTranscriptState(e);this.cachedTranscript=l,this.transcript=l,this.discovered=!0}catch(t){this.error=t instanceof Error?t.message:String(t)}finally{this.loading=!1}}}async handleRunMessage(e){if(!(!e||typeof e!="object"))switch(e.type){case"load-transcript":{if(this.cachedTranscript&&this.cachedTranscript.status!=="error")this.transcript={...this.cachedTranscript};else if(this.runIdInput.trim()){let t=await this.fetchTranscriptState(this.runIdInput.trim());this.cachedTranscript=t,this.transcript=t}else this.transcript={status:"absent",message:"No run selected."};return}case"open-thread":this.subTab="thread";return;case"refresh":this.runIdInput.trim()?await this.loadRun(this.runIdInput.trim()):await this.discoverRuns();return;case"copy-run-id":this.runIdInput&&await navigator.clipboard?.writeText(this.runIdInput).catch(()=>{});return;case"copy-trace-id":await navigator.clipboard?.writeText(e.traceId).catch(()=>{});return;default:return}}render(){let e=!this.loading&&!this.runView&&this.discovered,t=!!(this.threadView&&this.threadLayout&&this.threadFocus);return i`
      <header class="runs-header">
        <span class="title">Runs ${this.runIdInput?`\xB7 ${this.runIdInput}`:""}</span>
        <input
          class="run-input"
          aria-label="Run ID"
          placeholder="supplier-risk-audit"
          .value=${this.runIdInput}
          @input=${n=>{this.runIdInput=n.target.value}}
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
          @click=${()=>{this.subTab="thread"}}
        >
          Thread Graph
        </button>
      </header>
      ${this.recentRuns.length?i`<nav class="recent-runs" aria-label="Recent runs">
            <span class="recent-label">Recent:</span>
            ${this.recentRuns.map(n=>i`<button
                type="button"
                data-run-id=${n.runId}
                aria-pressed=${this.runIdInput===n.runId?"true":"false"}
                @click=${()=>void this.loadRun(n.runId)}
              >
                ${n.title} (${n.status})
              </button>`)}
          </nav>`:c}
      <main class="runs-body">
        ${this.error?i`<div class="error-box">${this.error}</div>`:c}
        ${this.loading?i`<div class="muted">Loading run ${this.runIdInput}…</div>`:c}
        ${e?i`<div class="empty-state" role="status">
              No runs recorded yet. Trigger a skill or enter a run ID above.
            </div>`:this.subTab==="detail"?this.runView?i`<escurel-run-detail
                  .view=${this.runView}
                  .transcript=${this.transcript}
                  @escurel-message=${n=>void this.handleRunMessage(n.detail)}
                ></escurel-run-detail>`:c:t?i`<escurel-thread-canvas
                  .view=${this.threadView}
                  .layout=${this.threadLayout}
                  .focus=${this.threadFocus}
                ></escurel-thread-canvas>`:i`<div class="empty-state" role="status">
                  No lineage graph available for this run yet.
                </div>`}
      </main>
    `}};u([v({attribute:!1})],I.prototype,"transport",2),u([v({type:String})],I.prototype,"initialRunId",2),u([g()],I.prototype,"recentRuns",2),u([g()],I.prototype,"runView",2),u([g()],I.prototype,"transcript",2),u([g()],I.prototype,"threadView",2),u([g()],I.prototype,"threadLayout",2),u([g()],I.prototype,"threadFocus",2),u([g()],I.prototype,"subTab",2),u([g()],I.prototype,"loading",2),u([g()],I.prototype,"discovered",2),u([g()],I.prototype,"error",2),u([g()],I.prototype,"runIdInput",2);customElements.get("escurel-runs-panel")||customElements.define("escurel-runs-panel",I);function Fo(s){return s.map((r,e)=>{let t=r.metadata??{},n=typeof t.run_id=="string"?t.run_id:void 0;return r.role==="assistant"?{kind:"assistant",key:r.msg_id??`row-${e}`,text:r.content,ts:r.ts,status:"ok",...n?{runId:n}:{},drafts:[]}:{kind:"user",key:r.msg_id??`row-${e}`,text:r.content,ts:r.ts}})}var j=class extends x{constructor(){super(...arguments);this.channel="#supply-chain";this.channels=["#supply-chain","#ops","#general"];this.messages=[];this.sending=!1;this.newChatCounter=1}static{this.styles=[T,y`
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
    `]}updated(e){(e.has("transport")||e.has("channel"))&&this.transport&&queueMicrotask(()=>void this.loadMessages())}async loadMessages(){if(this.transport?.listMessages){this.error=void 0;try{let e=await this.transport.listMessages({chat_group_id:this.channel,limit:100,direction:"asc"});this.messages=e.messages??[]}catch(e){this.error=e instanceof Error?e.message:String(e)}}}async sendMessage(e){let t=e.trim();if(!(!t||!this.transport?.appendMessage||this.sending)){this.sending=!0,this.error=void 0;try{await this.transport.appendMessage({chat_group_id:this.channel,role:"user",content:t}),await this.loadMessages()}catch(n){this.error=n instanceof Error?n.message:String(n)}finally{this.sending=!1}}}async handleChatMessage(e){if(!(!e||typeof e!="object"))switch(e.type){case"send":await this.sendMessage(e.text);return;case"open-conversation":this.channels.includes(e.key)&&(this.channel=e.key);return;case"new-chat":{let t=`#chat-${this.newChatCounter++}`;this.channels=[...this.channels,t],this.messages=[],this.channel=t;return}case"show-run":{let t=this.buildChatState().rows.find(n=>n.key===e.key);t?.kind==="assistant"&&t.runId&&this.dispatchEvent(new CustomEvent("escurel-open-run",{detail:{runId:t.runId},bubbles:!0,composed:!0}));return}case"open-wikilink":this.dispatchEvent(new CustomEvent("escurel-wikilink",{detail:e.wikilink,bubbles:!0,composed:!0}));return;case"review-draft":this.dispatchEvent(new CustomEvent("escurel-review-draft",{detail:{key:e.key,index:e.index},bubbles:!0,composed:!0}));return;default:return}}buildChatState(){return{status:"ready",recent:this.channels.map(e=>({key:e,title:e,when:""})),current:{key:this.channel,title:this.channel},rows:Fo(this.messages),focus:[],canSend:!this.sending}}render(){return i`
      ${this.error?i`<div class="error-box">${this.error}</div>`:c}
      <div class="chat-host">
        <escurel-chat
          .state=${this.buildChatState()}
          @escurel-message=${e=>void this.handleChatMessage(e.detail)}
        ></escurel-chat>
      </div>
    `}};u([v({attribute:!1})],j.prototype,"transport",2),u([v({type:String})],j.prototype,"channel",2),u([v({type:Array})],j.prototype,"channels",2),u([g()],j.prototype,"messages",2),u([g()],j.prototype,"sending",2),u([g()],j.prototype,"error",2);customElements.get("escurel-chat-panel")||customElements.define("escurel-chat-panel",j);function Nc(s){return new G({workspace:s})}function Oc(s,r){let e=document.createElement("escurel-knowledge-explorer");return r.initialPageId&&(e.initialPageId=r.initialPageId),e.transport=new G({workspace:r.workspace}),s.replaceChildren(e),e}function zc(s,r){let e=document.createElement("escurel-inspector-shell");return r.activeTab&&(e.activeTab=r.activeTab),r.initialQueryRef&&(e.initialQueryRef=r.initialQueryRef),e.transport=new G({workspace:r.workspace}),s.replaceChildren(e),e}function Dc(s,r){let e=document.createElement("escurel-runs-panel");return r.initialRunId&&(e.initialRunId=r.initialRunId),e.transport=new G({workspace:r.workspace}),s.replaceChildren(e),e}function Wc(s,r){let e=document.createElement("escurel-chat-panel");return r.channel&&(e.channel=r.channel),r.channels&&(e.channels=r.channels),e.transport=new G({workspace:r.workspace}),s.replaceChildren(e),e}export{ir as AGENT_SKILL_ID,Nt as EscurelChat,j as EscurelChatPanel,At as EscurelDetails,_ as EscurelInspectorShell,A as EscurelKnowledgeExplorer,Te as EscurelOverview,ie as EscurelPageAsUi,et as EscurelReviewPreview,F as EscurelRunDetail,ge as EscurelRunTranscript,I as EscurelRunsPanel,Re as EscurelSkillPage,P as EscurelThreadCanvas,ql as MAX_ZOOM,Hl as MIN_ZOOM,ti as NIDOREL_LIGHT_CSS,Ys as NIDOREL_LIGHT_TOKENS,G as TauriTransport,dr as buildListInstancesArgs,xs as clampZoom,Nc as createTauriTransport,ft as deriveCapabilities,or as fieldRows,ys as fitToBounds,Wc as mountEscurelChat,Oc as mountEscurelExplorer,zc as mountEscurelInspector,Dc as mountEscurelRuns,cr as normalizeNeighbours,vt as normalizeToolDescriptors,ws as panToReveal,bs as personIcon,pr as resolveCapabilities,Pe as splitButton,T as theme,lr as toServerNeighbourDirection,vs as typeIcon,ar as unwrapMcpToolResult,Ft as zoomAboutPoint};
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
