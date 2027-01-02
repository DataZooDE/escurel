var $t=Object.defineProperty;var yt=Object.getOwnPropertyDescriptor;var cr=(t,e,n,r)=>{for(var o=r>1?void 0:r?yt(e,n):e,i=t.length-1,s;i>=0;i--)(s=t[i])&&(o=(r?s(e,n,o):s(o))||o);return r&&o&&$t(e,n,o),o};var ee=globalThis,te=ee.ShadowRoot&&(ee.ShadyCSS===void 0||ee.ShadyCSS.nativeShadow)&&"adoptedStyleSheets"in Document.prototype&&"replace"in CSSStyleSheet.prototype,pe=Symbol(),Be=new WeakMap,V=class{constructor(e,n,r){if(this._$cssResult$=!0,r!==pe)throw Error("CSSResult is not constructable. Use `unsafeCSS` or `css` instead.");this.cssText=e,this.t=n}get styleSheet(){let e=this.o,n=this.t;if(te&&e===void 0){let r=n!==void 0&&n.length===1;r&&(e=Be.get(n)),e===void 0&&((this.o=e=new CSSStyleSheet).replaceSync(this.cssText),r&&Be.set(n,e))}return e}toString(){return this.cssText}},Pe=t=>new V(typeof t=="string"?t:t+"",void 0,pe),L=(t,...e)=>{let n=t.length===1?t[0]:e.reduce((r,o,i)=>r+(s=>{if(s._$cssResult$===!0)return s.cssText;if(typeof s=="number")return s;throw Error("Value passed to 'css' function must be a 'css' function result: "+s+". Use 'unsafeCSS' to pass non-literal values, but take care to ensure page security.")})(o)+t[i+1],t[0]);return new V(n,t,pe)},Oe=(t,e)=>{if(te)t.adoptedStyleSheets=e.map(n=>n instanceof CSSStyleSheet?n:n.styleSheet);else for(let n of e){let r=document.createElement("style"),o=ee.litNonce;o!==void 0&&r.setAttribute("nonce",o),r.textContent=n.cssText,t.appendChild(r)}},fe=te?t=>t:t=>t instanceof CSSStyleSheet?(e=>{let n="";for(let r of e.cssRules)n+=r.cssText;return Pe(n)})(t):t;var{is:wt,defineProperty:_t,getOwnPropertyDescriptor:At,getOwnPropertyNames:Ct,getOwnPropertySymbols:Et,getPrototypeOf:St}=Object,re=globalThis,De=re.trustedTypes,zt=De?De.emptyScript:"",Tt=re.reactiveElementPolyfillSupport,j=(t,e)=>t,K={toAttribute(t,e){switch(e){case Boolean:t=t?zt:null;break;case Object:case Array:t=t==null?t:JSON.stringify(t)}return t},fromAttribute(t,e){let n=t;switch(e){case Boolean:n=t!==null;break;case Number:n=t===null?null:Number(t);break;case Object:case Array:try{n=JSON.parse(t)}catch{n=null}}return n}},ne=(t,e)=>!wt(t,e),Ne={attribute:!0,type:String,converter:K,reflect:!1,useDefault:!1,hasChanged:ne};Symbol.metadata??=Symbol("metadata"),re.litPropertyMetadata??=new WeakMap;var I=class extends HTMLElement{static addInitializer(e){this._$Ei(),(this.l??=[]).push(e)}static get observedAttributes(){return this.finalize(),this._$Eh&&[...this._$Eh.keys()]}static createProperty(e,n=Ne){if(n.state&&(n.attribute=!1),this._$Ei(),this.prototype.hasOwnProperty(e)&&((n=Object.create(n)).wrapped=!0),this.elementProperties.set(e,n),!n.noAccessor){let r=Symbol(),o=this.getPropertyDescriptor(e,r,n);o!==void 0&&_t(this.prototype,e,o)}}static getPropertyDescriptor(e,n,r){let{get:o,set:i}=At(this.prototype,e)??{get(){return this[n]},set(s){this[n]=s}};return{get:o,set(s){let a=o?.call(this);i?.call(this,s),this.requestUpdate(e,a,r)},configurable:!0,enumerable:!0}}static getPropertyOptions(e){return this.elementProperties.get(e)??Ne}static _$Ei(){if(this.hasOwnProperty(j("elementProperties")))return;let e=St(this);e.finalize(),e.l!==void 0&&(this.l=[...e.l]),this.elementProperties=new Map(e.elementProperties)}static finalize(){if(this.hasOwnProperty(j("finalized")))return;if(this.finalized=!0,this._$Ei(),this.hasOwnProperty(j("properties"))){let n=this.properties,r=[...Ct(n),...Et(n)];for(let o of r)this.createProperty(o,n[o])}let e=this[Symbol.metadata];if(e!==null){let n=litPropertyMetadata.get(e);if(n!==void 0)for(let[r,o]of n)this.elementProperties.set(r,o)}this._$Eh=new Map;for(let[n,r]of this.elementProperties){let o=this._$Eu(n,r);o!==void 0&&this._$Eh.set(o,n)}this.elementStyles=this.finalizeStyles(this.styles)}static finalizeStyles(e){let n=[];if(Array.isArray(e)){let r=new Set(e.flat(1/0).reverse());for(let o of r)n.unshift(fe(o))}else e!==void 0&&n.push(fe(e));return n}static _$Eu(e,n){let r=n.attribute;return r===!1?void 0:typeof r=="string"?r:typeof e=="string"?e.toLowerCase():void 0}constructor(){super(),this._$Ep=void 0,this.isUpdatePending=!1,this.hasUpdated=!1,this._$Em=null,this._$Ev()}_$Ev(){this._$ES=new Promise(e=>this.enableUpdating=e),this._$AL=new Map,this._$E_(),this.requestUpdate(),this.constructor.l?.forEach(e=>e(this))}addController(e){(this._$EO??=new Set).add(e),this.renderRoot!==void 0&&this.isConnected&&e.hostConnected?.()}removeController(e){this._$EO?.delete(e)}_$E_(){let e=new Map,n=this.constructor.elementProperties;for(let r of n.keys())this.hasOwnProperty(r)&&(e.set(r,this[r]),delete this[r]);e.size>0&&(this._$Ep=e)}createRenderRoot(){let e=this.shadowRoot??this.attachShadow(this.constructor.shadowRootOptions);return Oe(e,this.constructor.elementStyles),e}connectedCallback(){this.renderRoot??=this.createRenderRoot(),this.enableUpdating(!0),this._$EO?.forEach(e=>e.hostConnected?.())}enableUpdating(e){}disconnectedCallback(){this._$EO?.forEach(e=>e.hostDisconnected?.())}attributeChangedCallback(e,n,r){this._$AK(e,r)}_$ET(e,n){let r=this.constructor.elementProperties.get(e),o=this.constructor._$Eu(e,r);if(o!==void 0&&r.reflect===!0){let i=(r.converter?.toAttribute!==void 0?r.converter:K).toAttribute(n,r.type);this._$Em=e,i==null?this.removeAttribute(o):this.setAttribute(o,i),this._$Em=null}}_$AK(e,n){let r=this.constructor,o=r._$Eh.get(e);if(o!==void 0&&this._$Em!==o){let i=r.getPropertyOptions(o),s=typeof i.converter=="function"?{fromAttribute:i.converter}:i.converter?.fromAttribute!==void 0?i.converter:K;this._$Em=o;let a=s.fromAttribute(n,i.type);this[o]=a??this._$Ej?.get(o)??a,this._$Em=null}}requestUpdate(e,n,r,o=!1,i){if(e!==void 0){let s=this.constructor;if(o===!1&&(i=this[e]),r??=s.getPropertyOptions(e),!((r.hasChanged??ne)(i,n)||r.useDefault&&r.reflect&&i===this._$Ej?.get(e)&&!this.hasAttribute(s._$Eu(e,r))))return;this.C(e,n,r)}this.isUpdatePending===!1&&(this._$ES=this._$EP())}C(e,n,{useDefault:r,reflect:o,wrapped:i},s){r&&!(this._$Ej??=new Map).has(e)&&(this._$Ej.set(e,s??n??this[e]),i!==!0||s!==void 0)||(this._$AL.has(e)||(this.hasUpdated||r||(n=void 0),this._$AL.set(e,n)),o===!0&&this._$Em!==e&&(this._$Eq??=new Set).add(e))}async _$EP(){this.isUpdatePending=!0;try{await this._$ES}catch(n){Promise.reject(n)}let e=this.scheduleUpdate();return e!=null&&await e,!this.isUpdatePending}scheduleUpdate(){return this.performUpdate()}performUpdate(){if(!this.isUpdatePending)return;if(!this.hasUpdated){if(this.renderRoot??=this.createRenderRoot(),this._$Ep){for(let[o,i]of this._$Ep)this[o]=i;this._$Ep=void 0}let r=this.constructor.elementProperties;if(r.size>0)for(let[o,i]of r){let{wrapped:s}=i,a=this[o];s!==!0||this._$AL.has(o)||a===void 0||this.C(o,void 0,i,a)}}let e=!1,n=this._$AL;try{e=this.shouldUpdate(n),e?(this.willUpdate(n),this._$EO?.forEach(r=>r.hostUpdate?.()),this.update(n)):this._$EM()}catch(r){throw e=!1,this._$EM(),r}e&&this._$AE(n)}willUpdate(e){}_$AE(e){this._$EO?.forEach(n=>n.hostUpdated?.()),this.hasUpdated||(this.hasUpdated=!0,this.firstUpdated(e)),this.updated(e)}_$EM(){this._$AL=new Map,this.isUpdatePending=!1}get updateComplete(){return this.getUpdateComplete()}getUpdateComplete(){return this._$ES}shouldUpdate(e){return!0}update(e){this._$Eq&&=this._$Eq.forEach(n=>this._$ET(n,this[n])),this._$EM()}updated(e){}firstUpdated(e){}};I.elementStyles=[],I.shadowRootOptions={mode:"open"},I[j("elementProperties")]=new Map,I[j("finalized")]=new Map,Tt?.({ReactiveElement:I}),(re.reactiveElementVersions??=[]).push("2.1.2");var $e=globalThis,qe=t=>t,oe=$e.trustedTypes,He=oe?oe.createPolicy("lit-html",{createHTML:t=>t}):void 0,Xe="$lit$",M=`lit$${Math.random().toFixed(9).slice(2)}$`,Qe="?"+M,It=`<${Qe}>`,O=document,Q=()=>O.createComment(""),Z=t=>t===null||typeof t!="object"&&typeof t!="function",ye=Array.isArray,Ft=t=>ye(t)||typeof t?.[Symbol.iterator]=="function",me=`[ 	
\f\r]`,X=/<(?:(!--|\/[^a-zA-Z])|(\/?[a-zA-Z][^>\s]*)|(\/?$))/g,Ue=/-->/g,We=/>/g,B=RegExp(`>|${me}(?:([^\\s"'>=/]+)(${me}*=${me}*(?:[^ 	
\f\r"'\`<>=]|("|')|))|$)`,"g"),Ve=/'/g,je=/"/g,Ze=/^(?:script|style|textarea|title)$/i,we=t=>(e,...n)=>({_$litType$:t,strings:e,values:n}),v=we(1),R=we(2),mr=we(3),D=Symbol.for("lit-noChange"),w=Symbol.for("lit-nothing"),Ke=new WeakMap,P=O.createTreeWalker(O,129);function Ge(t,e){if(!ye(t)||!t.hasOwnProperty("raw"))throw Error("invalid template strings array");return He!==void 0?He.createHTML(e):e}var Mt=(t,e)=>{let n=t.length-1,r=[],o,i=e===2?"<svg>":e===3?"<math>":"",s=X;for(let a=0;a<n;a++){let l=t[a],m,d,g=-1,y=0;for(;y<l.length&&(s.lastIndex=y,d=s.exec(l),d!==null);)y=s.lastIndex,s===X?d[1]==="!--"?s=Ue:d[1]!==void 0?s=We:d[2]!==void 0?(Ze.test(d[2])&&(o=RegExp("</"+d[2],"g")),s=B):d[3]!==void 0&&(s=B):s===B?d[0]===">"?(s=o??X,g=-1):d[1]===void 0?g=-2:(g=s.lastIndex-d[2].length,m=d[1],s=d[3]===void 0?B:d[3]==='"'?je:Ve):s===je||s===Ve?s=B:s===Ue||s===We?s=X:(s=B,o=void 0);let b=s===B&&t[a+1].startsWith("/>")?" ":"";i+=s===X?l+It:g>=0?(r.push(m),l.slice(0,g)+Xe+l.slice(g)+M+b):l+M+(g===-2?a:b)}return[Ge(t,i+(t[n]||"<?>")+(e===2?"</svg>":e===3?"</math>":"")),r]},G=class t{constructor({strings:e,_$litType$:n},r){let o;this.parts=[];let i=0,s=0,a=e.length-1,l=this.parts,[m,d]=Mt(e,n);if(this.el=t.createElement(m,r),P.currentNode=this.el.content,n===2||n===3){let g=this.el.content.firstChild;g.replaceWith(...g.childNodes)}for(;(o=P.nextNode())!==null&&l.length<a;){if(o.nodeType===1){if(o.hasAttributes())for(let g of o.getAttributeNames())if(g.endsWith(Xe)){let y=d[s++],b=o.getAttribute(g).split(M),_=/([.?@])?(.*)/.exec(y);l.push({type:1,index:i,name:_[2],strings:b,ctor:_[1]==="."?ve:_[1]==="?"?be:_[1]==="@"?xe:q}),o.removeAttribute(g)}else g.startsWith(M)&&(l.push({type:6,index:i}),o.removeAttribute(g));if(Ze.test(o.tagName)){let g=o.textContent.split(M),y=g.length-1;if(y>0){o.textContent=oe?oe.emptyScript:"";for(let b=0;b<y;b++)o.append(g[b],Q()),P.nextNode(),l.push({type:2,index:++i});o.append(g[y],Q())}}}else if(o.nodeType===8)if(o.data===Qe)l.push({type:2,index:i});else{let g=-1;for(;(g=o.data.indexOf(M,g+1))!==-1;)l.push({type:7,index:i}),g+=M.length-1}i++}}static createElement(e,n){let r=O.createElement("template");return r.innerHTML=e,r}};function N(t,e,n=t,r){if(e===D)return e;let o=r!==void 0?n._$Co?.[r]:n._$Cl,i=Z(e)?void 0:e._$litDirective$;return o?.constructor!==i&&(o?._$AO?.(!1),i===void 0?o=void 0:(o=new i(t),o._$AT(t,n,r)),r!==void 0?(n._$Co??=[])[r]=o:n._$Cl=o),o!==void 0&&(e=N(t,o._$AS(t,e.values),o,r)),e}var ge=class{constructor(e,n){this._$AV=[],this._$AN=void 0,this._$AD=e,this._$AM=n}get parentNode(){return this._$AM.parentNode}get _$AU(){return this._$AM._$AU}u(e){let{el:{content:n},parts:r}=this._$AD,o=(e?.creationScope??O).importNode(n,!0);P.currentNode=o;let i=P.nextNode(),s=0,a=0,l=r[0];for(;l!==void 0;){if(s===l.index){let m;l.type===2?m=new J(i,i.nextSibling,this,e):l.type===1?m=new l.ctor(i,l.name,l.strings,this,e):l.type===6&&(m=new ke(i,this,e)),this._$AV.push(m),l=r[++a]}s!==l?.index&&(i=P.nextNode(),s++)}return P.currentNode=O,o}p(e){let n=0;for(let r of this._$AV)r!==void 0&&(r.strings!==void 0?(r._$AI(e,r,n),n+=r.strings.length-2):r._$AI(e[n])),n++}},J=class t{get _$AU(){return this._$AM?._$AU??this._$Cv}constructor(e,n,r,o){this.type=2,this._$AH=w,this._$AN=void 0,this._$AA=e,this._$AB=n,this._$AM=r,this.options=o,this._$Cv=o?.isConnected??!0}get parentNode(){let e=this._$AA.parentNode,n=this._$AM;return n!==void 0&&e?.nodeType===11&&(e=n.parentNode),e}get startNode(){return this._$AA}get endNode(){return this._$AB}_$AI(e,n=this){e=N(this,e,n),Z(e)?e===w||e==null||e===""?(this._$AH!==w&&this._$AR(),this._$AH=w):e!==this._$AH&&e!==D&&this._(e):e._$litType$!==void 0?this.$(e):e.nodeType!==void 0?this.T(e):Ft(e)?this.k(e):this._(e)}O(e){return this._$AA.parentNode.insertBefore(e,this._$AB)}T(e){this._$AH!==e&&(this._$AR(),this._$AH=this.O(e))}_(e){this._$AH!==w&&Z(this._$AH)?this._$AA.nextSibling.data=e:this.T(O.createTextNode(e)),this._$AH=e}$(e){let{values:n,_$litType$:r}=e,o=typeof r=="number"?this._$AC(e):(r.el===void 0&&(r.el=G.createElement(Ge(r.h,r.h[0]),this.options)),r);if(this._$AH?._$AD===o)this._$AH.p(n);else{let i=new ge(o,this),s=i.u(this.options);i.p(n),this.T(s),this._$AH=i}}_$AC(e){let n=Ke.get(e.strings);return n===void 0&&Ke.set(e.strings,n=new G(e)),n}k(e){ye(this._$AH)||(this._$AH=[],this._$AR());let n=this._$AH,r,o=0;for(let i of e)o===n.length?n.push(r=new t(this.O(Q()),this.O(Q()),this,this.options)):r=n[o],r._$AI(i),o++;o<n.length&&(this._$AR(r&&r._$AB.nextSibling,o),n.length=o)}_$AR(e=this._$AA.nextSibling,n){for(this._$AP?.(!1,!0,n);e!==this._$AB;){let r=qe(e).nextSibling;qe(e).remove(),e=r}}setConnected(e){this._$AM===void 0&&(this._$Cv=e,this._$AP?.(e))}},q=class{get tagName(){return this.element.tagName}get _$AU(){return this._$AM._$AU}constructor(e,n,r,o,i){this.type=1,this._$AH=w,this._$AN=void 0,this.element=e,this.name=n,this._$AM=o,this.options=i,r.length>2||r[0]!==""||r[1]!==""?(this._$AH=Array(r.length-1).fill(new String),this.strings=r):this._$AH=w}_$AI(e,n=this,r,o){let i=this.strings,s=!1;if(i===void 0)e=N(this,e,n,0),s=!Z(e)||e!==this._$AH&&e!==D,s&&(this._$AH=e);else{let a=e,l,m;for(e=i[0],l=0;l<i.length-1;l++)m=N(this,a[r+l],n,l),m===D&&(m=this._$AH[l]),s||=!Z(m)||m!==this._$AH[l],m===w?e=w:e!==w&&(e+=(m??"")+i[l+1]),this._$AH[l]=m}s&&!o&&this.j(e)}j(e){e===w?this.element.removeAttribute(this.name):this.element.setAttribute(this.name,e??"")}},ve=class extends q{constructor(){super(...arguments),this.type=3}j(e){this.element[this.name]=e===w?void 0:e}},be=class extends q{constructor(){super(...arguments),this.type=4}j(e){this.element.toggleAttribute(this.name,!!e&&e!==w)}},xe=class extends q{constructor(e,n,r,o,i){super(e,n,r,o,i),this.type=5}_$AI(e,n=this){if((e=N(this,e,n,0)??w)===D)return;let r=this._$AH,o=e===w&&r!==w||e.capture!==r.capture||e.once!==r.once||e.passive!==r.passive,i=e!==w&&(r===w||o);o&&this.element.removeEventListener(this.name,this,r),i&&this.element.addEventListener(this.name,this,e),this._$AH=e}handleEvent(e){typeof this._$AH=="function"?this._$AH.call(this.options?.host??this.element,e):this._$AH.handleEvent(e)}},ke=class{constructor(e,n,r){this.element=e,this.type=6,this._$AN=void 0,this._$AM=n,this.options=r}get _$AU(){return this._$AM._$AU}_$AI(e){N(this,e)}};var Rt=$e.litHtmlPolyfillSupport;Rt?.(G,J),($e.litHtmlVersions??=[]).push("3.3.3");var Je=(t,e,n)=>{let r=n?.renderBefore??e,o=r._$litPart$;if(o===void 0){let i=n?.renderBefore??null;r._$litPart$=o=new J(e.insertBefore(Q(),i),i,void 0,n??{})}return o._$AI(t),o};var _e=globalThis,H=class extends I{constructor(){super(...arguments),this.renderOptions={host:this},this._$Do=void 0}createRenderRoot(){let e=super.createRenderRoot();return this.renderOptions.renderBefore??=e.firstChild,e}update(e){let n=this.render();this.hasUpdated||(this.renderOptions.isConnected=this.isConnected),super.update(e),this._$Do=Je(n,this.renderRoot,this.renderOptions)}connectedCallback(){super.connectedCallback(),this._$Do?.setConnected(!0)}disconnectedCallback(){super.disconnectedCallback(),this._$Do?.setConnected(!1)}render(){return D}};H._$litElement$=!0,H.finalized=!0,_e.litElementHydrateSupport?.({LitElement:H});var Lt=_e.litElementPolyfillSupport;Lt?.({LitElement:H});(_e.litElementVersions??=[]).push("4.2.2");var zr=L`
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
    font-family: var(--vscode-font-family, "Lato", "Roboto", system-ui, -apple-system, sans-serif);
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
  input::placeholder,
  textarea::placeholder {
    color: var(--escurel-muted);
    opacity: 1;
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
`,Tr=L`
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
`,Ir=L`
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
`;var Bt={attribute:!0,type:String,converter:K,reflect:!1,hasChanged:ne},Pt=(t=Bt,e,n)=>{let{kind:r,metadata:o}=n,i=globalThis.litPropertyMetadata.get(o);if(i===void 0&&globalThis.litPropertyMetadata.set(o,i=new Map),r==="setter"&&((t=Object.create(t)).wrapped=!0),i.set(n.name,t),r==="accessor"){let{name:s}=n;return{set(a){let l=e.get.call(this);e.set.call(this,a),this.requestUpdate(s,l,t,!0,a)},init(a){return a!==void 0&&this.C(s,void 0,t,a),a}}}if(r==="setter"){let{name:s}=n;return function(a){let l=this[s];e.call(this,a),this.requestUpdate(s,l,t,!0,a)}}throw Error("Unsupported decorator location: "+r)};function Ye(t){return(e,n)=>typeof n=="object"?Pt(t,e,n):((r,o,i)=>{let s=o.hasOwnProperty(i);return o.constructor.createProperty(i,r),s?Object.getOwnPropertyDescriptor(o,i):void 0})(t,e,n)}function Br(t){return Ye({...t,state:!0,attribute:!1})}var Ot=/^(?:https?:\/\/)?(?:www\.)?([a-z0-9-]+(?:\.[a-z0-9-]+)+)(?:[/:?#]|$)/i;function Ae(t){try{return new URL(t).host.replace(/^www\./i,"").toLowerCase()}catch{return""}}function et(t,e){if(!/^https?:/i.test(e))return!1;let n=Ot.exec(t.trim())?.[1]?.toLowerCase().replace(/^www\./,"");return n?n!==Ae(e):!1}var Dt=/^evolve-chart:([A-Za-z0-9_.-]{1,128})\/([a-z0-9_]{1,64})$/;function dt(t,e){return`${t}/${e}`}function ze(t){if(!t)return!1;let e=t.trim().toLowerCase();if(e==="{sql}")return!0;if(e.startsWith("{sql")&&e.endsWith("}")){let n=e.slice(4,-1);return n===""||n.startsWith(" ")||n.startsWith("	")||n.startsWith(",")}return e==="anofox-viz"||e==="anofox"||e==="viz"}function Nt(t){let e=t.trim();return e.length>=2&&(e.startsWith('"')&&e.endsWith('"')||e.startsWith("'")&&e.endsWith("'"))?e.slice(1,-1):e}function tt(t,e,n){if(!t)return;let r=t.trim();if(!/^\d+$/.test(r))return;let o=Number(r);if(Number.isSafeInteger(o))return Math.max(e,Math.min(n,o))}function Te(t){let e=new Map,n=[],r=!0;for(let y of t.replace(/\r\n?/g,`
`).split(`
`)){if(r){let b=y.trimStart();if(b.startsWith("#|")){let _=b.slice(2),F=_.indexOf(":");if(F!==-1){let u=_.slice(0,F).trim().toLowerCase(),h=Nt(_.slice(F+1));e.set(u,h)}continue}if(b===""&&e.size===0)continue;r=!1}n.push(y)}let o=e.get("include")?.toLowerCase()!=="false",i=e.get("label")||void 0,s=e.get("fig-cap")||e.get("tbl-cap")||e.get("caption")||void 0,a=e.get("fig-alt")||e.get("alt")||void 0,l=tt(e.get("width"),240,1600),m=tt(e.get("height"),120,1200),d=e.get("theme"),g=d!==void 0?d.trim().toLowerCase()==="dark"?"dark":"light":void 0;return{include:o,...i?{label:i}:{},...s?{caption:s}:{},...a?{alt:a}:{},...l!==void 0?{width:l}:{},...m!==void 0?{height:m}:{},...g?{theme:g}:{},sql:n.join(`
`)}}function cn(t,e=!1){return!Number.isFinite(t)||t<=0?e?360:760:t<=520?360:t<=700?600:t<=860?760:920}function dn(t){for(let e of Ie(t))if(e.t==="code"&&ze(e.lang)&&Te(e.v).include)return!0;return!1}function Ie(t){return le(String(t??"").replace(/\r\n?/g,`
`).split(`
`),0)}var qt=/^ {0,3}(=+|-+)[ \t]*$/,ut=/^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$/,ht=/^( {0,3})([-*+]|\d{1,9}[.)])([ \t]+)(.*)$/,rt=/^([ \t]*)([-*+]|\d{1,9}[.)])([ \t]+)(.*)$/,Ht=/^\[([ xX])\][ \t]+(.*)$/,Ut=/^\[!(NOTE|TIP|IMPORTANT|WARNING|CAUTION)\][ \t]*(.*)$/i,se=/^ {0,3}>[ \t]?(.*)$/;function Se(t){let e=0,n=0;for(;e<t.length&&t[e]===" "&&n<3;)e+=1,n+=1;let r=t[e];if(r!=="`"&&r!=="~")return null;let o=e;for(;e<t.length&&t[e]===r;)e+=1;if(e-o<3)return null;let s=t.slice(o,e),a=t.slice(e).trim();return{marker:s,info:a}}function Wt(t){let e=t.trim();if(e.length===0)return!1;let n=e.startsWith("|")?e.slice(1):e,o=(n.endsWith("|")?n.slice(0,-1):n).split("|");if(o.length===0)return!1;for(let i of o){let s=i.trim();if(s.length===0)return!1;let a=0,l=s.length;if(s[a]===":"&&(a+=1),l>a&&s[l-1]===":"&&(l-=1),l<=a)return!1;for(let m=a;m<l;m+=1)if(s[m]!=="-")return!1}return!0}function pt(t){let e=0,n=0;for(;e<t.length&&t[e]===" "&&n<3;)e+=1,n+=1;let r=0;for(;e<t.length&&t[e]==="#"&&r<=6;)e+=1,r+=1;if(r===0||r>6||e>=t.length||t[e]!==" "&&t[e]!=="	")return null;for(;e<t.length&&(t[e]===" "||t[e]==="	");)e+=1;let o=t.length;for(;o>e&&(t[o-1]===" "||t[o-1]==="	");)o-=1;let i=o;for(;i>e&&t[i-1]==="#";)i-=1;if(i<o&&(i===e||t[i-1]===" "||t[i-1]==="	"))for(o=i;o>e&&(t[o-1]===" "||t[o-1]==="	");)o-=1;return{level:r,content:t.slice(e,o)}}function ae(t){let e=0;for(let n=0;n<t.length;n+=1){let r=t[n];if(r===" ")e+=1;else if(r==="	")e+=4-e%4;else break}return e}function Vt(t){let e=1/0;for(let n of t){if(n.trim()==="")continue;let r=ae(n);r<e&&(e=r)}return!Number.isFinite(e)||e===0?t:t.map(n=>{let r=0,o=0;for(;o<n.length&&r<e;){let i=n[o];if(i===" ")r+=1,o+=1;else if(i==="	"){let s=4-r%4;r+=s,o+=1}else break}return n.slice(o)})}function nt(t,e){let n=t.trim();if(n.length<e.length)return!1;let r=e[0];for(let o=0;o<n.length;o+=1)if(n[o]!==r)return!1;return!0}function Ce(t){return pt(t)!==null||ut.test(t)||Se(t)!==null||se.test(t)||ht.test(t)}function ot(t,e){let n=t[e];if(!n||!n.includes("|")||e+1>=t.length||!Wt(t[e+1]))return!1;let r=Y(n),o=Y(t[e+1]);return r.length===o.length&&r.length>0}function le(t,e){let n=[],r=0;for(;r<t.length;){let o=t[r];if(o.trim()===""){r+=1;continue}let i=Se(o);if(i){let{marker:d,info:g}=i,y=[];for(r+=1;r<t.length&&!nt(t[r],d);)y.push(t[r]),r+=1;r+=1,n.push({t:"code",...g?{lang:g}:{},v:y.join(`
`)});continue}let s=pt(o);if(s){n.push({t:"h",level:s.level,c:U(s.content)}),r+=1;continue}if(ut.test(o)){n.push({t:"hr"}),r+=1;continue}if(ot(t,r)){let d=Y(o),g=Y(t[r+1]),y=[];for(r+=2;r<t.length&&t[r].includes("|")&&t[r].trim()!=="";)y.push(jt(Y(t[r]),d.length).map(U)),r+=1;n.push({t:"table",align:g.map(Kt),head:d.map(U),rows:y});continue}if(se.test(o)){let d=[];for(;r<t.length&&se.test(t[r]);)d.push(se.exec(t[r])[1]),r+=1;if(e>=6){n.push({t:"p",c:[{t:"text",v:d.join(" ")}]});continue}let g=d.length>0?Ut.exec(d[0].trim()):null;if(g){let y=g[1].toLowerCase(),b=g[2].trim(),_=b?[b,...d.slice(1)]:d.slice(1);n.push({t:"alert",variant:y,c:le(_,e+1)});continue}n.push({t:"quote",c:le(d,e+1)});continue}let a=ht.exec(o);if(a){let d=/\d/.test(a[2]),g=d?Number.parseInt(a[2],10):1,y=ae(a[1]),b=[],_=null;for(;r<t.length;){let c=t[r];if(c.trim()===""){if(_!==null&&b.length>0){b[b.length-1].childLines.push(""),r+=1;continue}let x=r+1;for(;x<t.length&&t[x].trim()==="";)x+=1;if(x>=t.length||b.length===0)break;let f=t[x],k=ae(f);if(k>y){let T=b[b.length-1];if(T.childLines.length>0||Ce(f.trimStart())||k>y){T.childLines.push(""),r=x;continue}}let A=rt.exec(f);if(A&&k===y&&/\d/.test(A[2])===d){r=x;continue}break}let p=ae(c),$=rt.exec(c);if($&&p<=y&&_===null){if(p===y&&/\d/.test($[2])===d){let x=Ht.exec($[4]);x?b.push({text:x[2],checked:x[1].toLowerCase()==="x",childLines:[]}):b.push({text:$[4],childLines:[]}),r+=1;continue}break}if(p>y&&b.length>0){let x=b[b.length-1],f=c.trimStart();if(_!==null){x.childLines.push(c),nt(f,_)&&(_=null),r+=1;continue}let k=Se(f);if($||x.childLines.length>0||k||Ce(f)){x.childLines.push(c),k&&(_=k.marker),r+=1;continue}x.text+=`
`+f,r+=1;continue}break}let F=b.map(c=>U(c.text.trimEnd())),u=b.some(c=>c.checked!==void 0),E=b.some(c=>c.childLines.length>0)?b.map(c=>{if(c.childLines.length===0)return;let p=Vt(c.childLines);if(e>=6){let $=p.map(f=>f.trim()).filter(f=>f.length>0);if($.length===0)return;let x=[];for(let f=0;f<$.length;f+=1)f>0&&x.push({t:"br"}),x.push({t:"text",v:$[f]});return[{t:"p",c:x}]}return le(p,e+1)}):void 0;n.push({t:d?"ol":"ul",...d&&g!==1?{start:g}:{},items:F,...u?{checked:b.map(c=>c.checked)}:{},...E?.some(Boolean)?{sub:E}:{}});continue}let l=[o.trimStart()];r+=1;let m=null;for(;r<t.length&&t[r].trim()!=="";){let d=t[r],g=qt.exec(d);if(g){m=g[1][0]==="="?1:2,r+=1;break}if(Ce(d)||ot(t,r))break;l.push(d.trimStart()),r+=1}l[l.length-1]=l[l.length-1].trimEnd(),m!==null?n.push({t:"h",level:m,c:U(l.join(`
`))}):n.push({t:"p",c:U(l.join(`
`))})}return n}function ft(t){let e=new Map,n=new Map,r=0;for(;r<t.length;)if(t[r]==="`"){let o=r;for(;r<t.length&&t[r]==="`";)r+=1;let i=r-o,s=e.get(i);s||(s=[],e.set(i,s)),s.push(o)}else r+=1;return{runs:e,cursors:n}}function mt(t,e,n){let r=t.runs.get(e);if(!r)return-1;let o=t.cursors.get(e)??0;for(;o<r.length&&r[o]<n;)o+=1;return t.cursors.set(e,o),o<r.length?r[o]:-1}function gt(t){let e=[],n=[],r=[];for(let o=0;o<t.length;o+=1){let i=t[o];i==="["?n.push(o):i===`
`?r.push(o):i==="]"&&t[o+1]==="]"&&e.push(o)}return{closes:e,opens:n,newlines:r,closeCur:0,openCur:0,nlCur:0}}function vt(t,e,n=!1){let r=e+2;for(;t.closeCur<t.closes.length&&t.closes[t.closeCur]<r;)t.closeCur+=1;if(t.closeCur>=t.closes.length)return-1;let o=t.closes[t.closeCur];for(;t.openCur<t.opens.length&&t.opens[t.openCur]<r;)t.openCur+=1;if(t.openCur<t.opens.length&&t.opens[t.openCur]<o)return-1;if(!n){for(;t.nlCur<t.newlines.length&&t.newlines[t.nlCur]<r;)t.nlCur+=1;if(t.nlCur<t.newlines.length&&t.newlines[t.nlCur]<o)return-1}return o}function Y(t){let e=t.includes("`")?ft(t):null,n=t.includes("[[")?gt(t):null,r=[],o="",i=0;for(;i<t.length;){let s=t[i];if(s==="\\"&&i+1<t.length){let a=t[i+1];if(a==="|"){o+="|",i+=2;continue}if(a==="\\"){o+="\\\\",i+=2;continue}if(a==="`"){o+="\\`",i+=2;continue}}if(s==="`"&&e){let a=1;for(;t[i+a]==="`";)a+=1;let l=mt(e,a,i+a);if(l!==-1){for(let m=i;m<l+a;m+=1)t[m]==="\\"&&t[m+1]==="|"?(o+="|",m+=1):o+=t[m];i=l+a;continue}o+=t.slice(i,i+a),i+=a;continue}if(s==="["&&t[i+1]==="["&&n){let a=vt(n,i);if(a!==-1&&t.slice(i+2,a).trim()!==""){o+=t.slice(i,a+2).replace(/\\\|/g,"|"),i=a+2;continue}}if(s==="|"){r.push(o),o="",i+=1;continue}o+=s,i+=1}return r.push(o),r.length>0&&r[0].trim()===""&&r.shift(),r.length>0&&r[r.length-1].trim()===""&&r.pop(),r.map(s=>s.trim())}function jt(t,e){if(e<=0)return[];if(t.length>e){let r=t.slice(0,e-1);return r.push(t.slice(e-1).join(" | ")),r}let n=t.slice();for(;n.length<e;)n.push("");return n}function Kt(t){let e=t.startsWith(":"),n=t.endsWith(":");return e&&n?"center":n?"right":e?"left":null}var Xt=/^(?:https?:\/\/|mailto:)\S+$/i,Qt=/[\\`*_[\]()#+\-.!|>~]/,Zt=/[!"#$%&'()*+,\-./:;<=>?@[\\\]^_`{|}~]/;function it(t){return Zt.test(t)||/\p{P}/u.test(t)}function st(t){if(!Xt.test(t))return!1;for(let e=0;e<t.length;e+=1)if(t.charCodeAt(e)<32)return!1;return!0}function Ee(t,e){let n=t[t.length-1];e.t==="text"&&n?.t==="text"?n.v+=e.v:t.push(e)}function Gt(t){let e=new Map,n=[];for(let r=0;r<t.length;r+=1){let o=t[r];o==="\\"?r+=1:o==="("?n.push(r):o===")"&&n.length>0&&e.set(n.pop(),r)}return e}function Jt(t,e,n){let r=0,o=t.length;for(;r<o;){let i=r+o>>>1;t[i]<e?r=i+1:o=i}return r<t.length&&t[r]<n}function Yt(t,e,n){let r=e;for(;r<n;){let o=t.charCodeAt(r);if(o===32||o===9||o===12||o===13||o===11)r+=1;else break}return r}function at(t,e,n){let r=t.slice(e,Math.min(n,e+8)).toLowerCase();return r.startsWith("http://")||r.startsWith("https://")||r.startsWith("mailto:")}function lt(t,e,n){let r=e;for(;r<n&&t.charCodeAt(r)>32&&!/\s/.test(t[r]);)r+=1;return t.slice(e,r)}function er(t,e,n){return(t==="*"?0:t==="_"?1:2)*6+e%3*2+(n?1:0)}function tr(t){let e=0;for(;t.length>0;){let n=t[t.length-1];if(n.kind!=="node"||n.node.t!=="text")break;let r=n.node.v,o=r.length;for(;o>0&&r[o-1]===" ";)o-=1;let i=r.length-o;if(i===0)break;if(e+=i,o===0)t.pop();else{n.node.v=r.slice(0,o);break}}return e}function C(t,e){if(e.length===0)return;let n=t[t.length-1];n&&n.kind==="node"&&n.node.t==="text"?n.node.v+=e:t.push({kind:"node",node:{t:"text",v:e}})}function ct(t,e){let n=[],r=[],o=0,i=()=>r.length>0?r[r.length-1].children:n,s=a=>{Ee(i(),a)};for(let a=e;a<t.length;a+=1){let l=t[a];if(l.kind==="node"){s(l.node);continue}if(l.kind==="bracket"){s({t:"text",v:l.v});continue}for(let m=0;m<l.closeTags.length;m+=1){if(o>0){o-=1;continue}let d=r.pop();if(!d)break;Ee(i(),{t:d.tag,c:d.children})}l.count>0&&s({t:"text",v:l.ch.repeat(l.count)});for(let m=l.openTags.length-1;m>=0;m-=1){let d=l.openTags[m];r.length>=16?o+=1:r.push({tag:d,children:[]})}}for(;r.length>0;){let a=r.pop();for(let l of a.children)Ee(i(),l)}return n}function U(t){if(t.length===0)return[];let e=t.includes("`")?ft(t):null,n=t.includes("[[")?gt(t):null,r=t.includes("(")?Gt(t):null,o=r&&t.includes(`
`)?[]:null;if(o)for(let h=0;h<t.length;h+=1)t[h]===`
`&&o.push(h);let i=[],s=[],a=0,l=0,m=null,d=null,g=0,y=h=>{h.prev=d,h.next=null,d?d.next=h:m=h,d=h,i.push(h)},b=h=>{h.prev?h.prev.next=h.next:m=h.next,h.next?h.next.prev=h.prev:d=h.prev,h.prev=null,h.next=null},_=h=>{h===null?(m=null,d=null):(h.next=null,d=h)},F=h=>{let E=h?h.seq:0,c=new Array(18).fill(E),p=h?h.next:m;for(;p!==null;){if(!p.canClose||p.count===0){p=p.next;continue}let $=er(p.ch,p.origCount,p.canOpen),x=c[$],f=p.prev,k=null;for(;f!==null&&f.seq>x;){if(f.ch===p.ch&&f.canOpen&&f.count>0){let S=f.ch==="~";if(!(!S&&(f.canClose||p.canOpen)&&(f.origCount+p.origCount)%3===0&&(f.origCount%3!==0||p.origCount%3!==0))&&(!S||f.count>=2&&p.count>=2)){k=f;break}}f=f.prev}if(!k){c[$]=p.prev?p.prev.seq:E;let S=p.next;p.canOpen||b(p),p=S;continue}let A=k.ch==="~"||k.count>=2&&p.count>=2?2:1,T=k.ch==="~"?"del":A===2?"strong":"em";if(k.openTags.push(T),p.closeTags.push(T),k.count-=A,p.count-=A,k.next=p,p.prev=k,k.count===0&&b(k),p.count===0){let S=p.next;b(p),p=S}}_(h)},u=0;for(;u<t.length;){let h=t[u];if(h==="\\"&&t[u+1]===`
`){i.push({kind:"node",node:{t:"br"}}),u+=2;continue}if(h==="\\"&&u+1<t.length&&Qt.test(t[u+1])){C(i,t[u+1]),u+=2;continue}if(h===`
`){(u>0&&t[u-1]===" "?tr(i):0)>=2?i.push({kind:"node",node:{t:"br"}}):C(i," "),u+=1;continue}if(h==="`"&&e){let c=1;for(;t[u+c]==="`";)c+=1;let p=mt(e,c,u+c);if(p!==-1){i.push({kind:"node",node:{t:"code",v:t.slice(u+c,p).trim()}}),u=p+c;continue}C(i,t.slice(u,u+c)),u+=c;continue}if(h==="["&&t[u+1]==="["&&n){let c=vt(n,u,!0);if(c!==-1){let p=t.slice(u+2,c);if(p.trim()!==""){let $=p.indexOf("|"),x=A=>(A.includes(`
`)?A.replace(/\s*\n\s*/g," "):A).trim(),f=x($===-1?p:p.slice(0,$)),k=$===-1?void 0:x(p.slice($+1));if(f){i.push({kind:"node",node:{t:"wikilink",target:f,...k?{label:k}:{}}}),u=c+2;continue}}}C(i,"["),u+=1;continue}if(h==="!"&&t[u+1]==="["&&t[u+2]!=="["){s.push({tokenIdx:i.length,labelStart:u+2,image:!0,epoch:a,prevDelim:d}),i.push({kind:"bracket",v:"!["}),u+=2;continue}if(h==="["){s.push({tokenIdx:i.length,labelStart:u+1,image:!1,epoch:a,prevDelim:d}),l+=1,i.push({kind:"bracket",v:"["}),u+=1;continue}if(h==="]"){let c=s.pop(),p=c!==void 0&&(c.image||c.epoch===a);if(c&&!c.image&&p&&l>0&&(l-=1),c&&p&&t[u+1]==="("&&r){let $=r.get(u+1);if($!==void 0&&(!o||!Jt(o,u+2,$))){let x=Yt(t,u+2,$);if(c.image){let f=lt(t,x,$),k=t.slice(c.labelStart,u);i.length=c.tokenIdx,_(c.prevDelim);let A=Dt.exec(f);A?i.push({kind:"node",node:{t:"chart",comparison:A[1],chart:A[2],alt:k}}):k.trim()!==""?C(i,k):f===""?C(i,"[image]"):at(t,x,$)&&st(f)?l>0?C(i,`[image: ${f}]`):i.push({kind:"node",node:{t:"link",href:f,c:[{t:"text",v:`[image: ${f}]`}]}}):/^[a-zA-Z][a-zA-Z0-9+.-]*:/.test(f)?C(i,t.slice(c.labelStart-2,$+1)):C(i,`[image: ${f}]`),u=$+1;continue}if(at(t,x,$)){let f=lt(t,x,$);if(st(f)){F(c.prevDelim);let k=ct(i,c.tokenIdx+1);i.length=c.tokenIdx,_(c.prevDelim),a+=1,l=0,i.push({kind:"node",node:{t:"link",href:f,c:k}}),u=$+1;continue}}}}C(i,"]"),u+=1;continue}if(h==="*"||h==="_"||h==="~"){let c=1;for(;t[u+c]===h;)c+=1;if(h==="~"&&c!==2){C(i,t.slice(u,u+c)),u+=c;continue}let p=u===0?" ":t[u-1],$=u+c>=t.length?" ":t[u+c],x=/\s/.test(p),f=/\s/.test($),k=it(p),A=it($),T=!f&&(!A||x||k),S=!x&&(!k||f||A),he=h==="_"?T&&(!S||k):T,Le=h==="_"?S&&(!T||A):S;!he&&!Le?C(i,t.slice(u,u+c)):(g+=1,y({kind:"delim",ch:h,count:c,origCount:c,canOpen:he,canClose:Le,seq:g,openTags:[],closeTags:[],prev:null,next:null})),u+=c;continue}let E=u+1;for(;E<t.length;){let c=t[E];if(c==="\\"||c===`
`||c==="`"||c==="["||c==="]"||c==="!"||c==="*"||c==="_"||c==="~")break;E+=1}C(i,t.slice(u,E)),u=E}return F(null),ct(i,0)}var W=(t,e)=>R`<svg class=${e} viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor"
    stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${t}</svg>`,pn=()=>W(R`<rect x="3.5" y="7" width="9" height="6.5" rx="1.2" /><path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2" />`,"lock"),fn=()=>W(R`<path d="M3 8.5l3.2 3L13 4.5" />`,"check"),mn=()=>W(R`<path d="M4 4l8 8M12 4l-8 8" />`,"cross"),bt=()=>W(R`<path d="M8 2.5l6 10.5H2z" /><path d="M8 7v3M8 11.6v.1" />`,"warn"),gn=()=>W(R`<path d="M13 8a5 5 0 0 1-8.6 3.4M3 8a5 5 0 0 1 8.6-3.4" /><path d="M11.6 2v2.6H9M4.4 14v-2.6H7" />`,"sync"),vn=()=>W(R`<circle cx="8" cy="8" r="5.5" /><path d="M8 5v3.2l2 1.3" />`,"clock");var rr={note:"Note",tip:"Tip",important:"Important",warning:"Warning",caution:"Caution"},nr={timeout:"Timed out",sql_error:"SQL error",sandbox_blocked:"Blocked by sandbox",safety_rejected:"Safety check failed",setup_failed:"Setup failed"},or={chart:"Chart",table:"Table",kpi:"KPI",map:"Map",diagram:"Diagram",dashboard:"Dashboard"},Fe,ce,Me,de=0,ir=/^data:image\/svg\+xml;base64,[A-Za-z0-9+/=]+$/;function sr(t,e,n){let r=t.alt?.trim();if(r)return r;let o=e.alt?.trim();if(o)return o;let i=or[e.kind]??"Visualization",s=!e.label||/^viz-\d+$/i.test(e.label),a=n?.trim()||(s?void 0:e.label),l=e.text_summary?.trim();return a&&l?`${i}: ${a} \u2014 ${l}`:a?`${i}: ${a}`:l?`${i}: ${l}`:`${i} visualization`}function ar(t){return t?nr[t]??"Render error":"Render error"}function wn(t,e,n,r){Fe=e,ce=n,Me=r,de=0;try{return v`${Ie(t).map(ue)}`}finally{Fe=void 0,ce=void 0,Me=void 0,de=0}}function Re(t){return t.map(e=>{switch(e.t){case"text":case"code":return e.v;case"wikilink":return e.label??e.target;case"chart":return e.alt;case"br":return`
`;default:return Re(e.c)}}).join("")}function z(t){return t.map(e=>{switch(e.t){case"text":return v`${e.v}`;case"strong":return v`<strong>${z(e.c)}</strong>`;case"em":return v`<em>${z(e.c)}</em>`;case"del":return v`<del>${z(e.c)}</del>`;case"code":return v`<code>${e.v}</code>`;case"br":return v`<br />`;case"link":return v`<a
          href=${e.href}
          rel="noopener noreferrer"
          class=${et(Re(e.c),e.href)?"link-mismatch":""}
          title=${`Opens ${Ae(e.href)||e.href}`}
          >${z(e.c)}</a
        >`;case"chart":{let n=Fe?.get(dt(e.comparison,e.chart));return n?v`<figure class="chart"><img src=${n.src} alt=${n.alt} /></figure>`:v`${e.alt}`}case"wikilink":return v`<button
          type="button"
          class="wikilink"
          title=${e.target}
          @click=${n=>n.currentTarget.dispatchEvent(new CustomEvent("escurel-wikilink",{detail:`[[${e.target}]]`,bubbles:!0,composed:!0}))}
        >
          ${e.label??e.target}
        </button>`}})}function xt(t,e,n){let r=n?.length?n.map(ue):w;if(e!==void 0){let o=Re(t).trim(),i=o?`${e?"Completed":"Incomplete"}: ${o}`:e?"Completed task":"Incomplete task";return v`<li class="task-item">
      <div class="task-row">
        <input
          type="checkbox"
          class="task-checkbox"
          disabled
          ?checked=${e}
          aria-label=${i}
        />
        <span class="task-label">${z(t)}</span>
      </div>
      ${r}
    </li>`}return v`<li>${z(t)}${r}</li>`}function ue(t){switch(t.t){case"h":return lr(t.level,z(t.c));case"p":return v`<p>${z(t.c)}</p>`;case"ul":return v`<ul class=${t.checked?"has-tasks":""}>
        ${t.items.map((e,n)=>xt(e,t.checked?.[n],t.sub?.[n]))}
      </ul>`;case"ol":return v`<ol
        class=${t.checked?"has-tasks":""}
        start=${t.start!==void 0&&t.start!==1?t.start:w}
      >
        ${t.items.map((e,n)=>xt(e,t.checked?.[n],t.sub?.[n]))}
      </ol>`;case"code":{if(ze(t.lang)){let n=Te(t.v);if(!n.include)return v``;let r=de;de+=1;let o=ce?.find(s=>n.label&&s.label===n.label)??ce?.find(s=>s.index===r),i=n.caption??o?.caption;if(o?.src&&ir.test(o.src)){let s=sr(n,o,i);return v`<figure
            class="anofox-viz"
            data-viz-kind=${o.kind}
            data-viz-label=${o.label??w}
          >
            ${o.active_filters?.length?v`<div
                  class="viz-active-filters"
                  role="region"
                  aria-label="Default filter values"
                >
                  <span class="viz-filters-label">Defaults:</span>
                  ${o.active_filters.map(a=>v`<span class="viz-filter-pill">
                      <span class="viz-filter-name">${a.name}</span> =
                      <span class="viz-filter-value">${a.value}</span>
                    </span>`)}
                  <span class="viz-filters-note">Static view uses declared defaults</span>
                </div>`:w}
            <img src=${o.src} alt=${s} />
            <div class="viz-footer">
              ${i?v`<figcaption>${i}</figcaption>`:v`<span></span>`}
              <div class="viz-footer-meta">
                ${o.truncated?v`<span class="viz-badge viz-truncated-badge">Data truncated</span>`:w}
                <details class="viz-sql">
                  <summary>SQL</summary>
                  <pre><code>${n.sql}</code></pre>
                </details>
              </div>
            </div>
            ${o.text_summary?v`<details class="viz-a11y-summary">
                  <summary>Data &amp; description</summary>
                  <div class="viz-a11y-body">${o.text_summary}</div>
                </details>`:w}
          </figure>`}if(o?.error){let s=ar(o.error_code),a=!!Me?.canRetry;return v`<figure
            class="anofox-viz anofox-viz-error"
            role="alert"
            data-viz-label=${o.label??w}
            data-viz-error-code=${o.error_code??w}
          >
            <div class="viz-error-head">
              <span class="viz-error-icon" aria-hidden="true">${bt()}</span>
              <span class="viz-badge viz-error-badge">${s}</span>
              ${a?v`<button
                    type="button"
                    class="viz-retry-btn"
                    @click=${l=>l.currentTarget.dispatchEvent(new CustomEvent("escurel-viz-retry",{detail:{...o.label?{label:o.label}:{},index:o.index},bubbles:!0,composed:!0}))}
                  >
                    Retry
                  </button>`:w}
            </div>
            <div class="viz-error-msg">${o.error}</div>
            ${i?v`<figcaption>${i}</figcaption>`:w}
            <details class="viz-sql">
              <summary>SQL</summary>
              <pre><code>${n.sql}</code></pre>
            </details>
          </figure>`}return v`<figure
          class="anofox-viz anofox-viz-pending"
          role="status"
          aria-busy="true"
        >
          <div class="viz-pending-msg">
            ${i?`${i} \u2014 `:""}Anofox visualization
          </div>
          <details class="viz-sql">
            <summary>SQL</summary>
            <pre><code>${n.sql}</code></pre>
          </details>
        </figure>`}let e=t.lang?.trim();return e?v`<pre class="has-lang" data-lang=${e}><span class="code-lang">${e}</span><code>${t.v}</code></pre>`:v`<pre><code>${t.v}</code></pre>`}case"quote":return v`<blockquote>${t.c.map(ue)}</blockquote>`;case"alert":return v`<div class=${`md-alert md-alert-${t.variant}`} role="note">
        <div class="md-alert-title">${rr[t.variant]}</div>
        <div class="md-alert-body">${t.c.map(ue)}</div>
      </div>`;case"hr":return v`<hr />`;case"table":return v`<div class="md-table-wrap table-wrap">
        <table>
          <thead>
            <tr>
              ${t.head.map((e,n)=>v`<th class=${kt(t.align[n])} scope="col">${z(e)}</th>`)}
            </tr>
          </thead>
          <tbody>
            ${t.rows.map(e=>v`<tr>
                  ${e.map((n,r)=>v`<td class=${kt(t.align[r])}>${z(n)}</td>`)}
                </tr>`)}
          </tbody>
        </table>
      </div>`}}function kt(t){return t?`align-${t}`:""}function lr(t,e){switch(t){case 1:return v`<h1>${e}</h1>`;case 2:return v`<h2>${e}</h2>`;case 3:return v`<h3>${e}</h3>`;case 4:return v`<h4>${e}</h4>`;case 5:return v`<h5>${e}</h5>`;default:return v`<h6>${e}</h6>`}}var _n=L`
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
  .md li > ul,
  .md li > ol {
    margin: 0.25em 0;
  }
  .md ul.has-tasks,
  .md ol.has-tasks {
    list-style: none;
    padding-left: 0.4em;
  }
  .md li.task-item > .task-row {
    display: flex;
    align-items: flex-start;
    gap: 6px;
  }
  .md li.task-item > .task-row > input.task-checkbox {
    margin: 0.22em 0 0;
    flex: none;
    cursor: default;
  }
  .md li.task-item > ul,
  .md li.task-item > ol {
    margin-left: 1.4em;
  }
  .md del {
    color: var(--escurel-muted);
    text-decoration: line-through;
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
    border-radius: 4px;
    overflow-x: auto;
  }
  .md pre.has-lang {
    padding: 0;
    border: 1px solid var(--escurel-border);
    overflow: hidden;
  }
  .md pre.has-lang .code-lang {
    display: flex;
    align-items: center;
    font-family: var(--vscode-font-family, system-ui, -apple-system, sans-serif);
    font-size: 0.72em;
    font-weight: 600;
    letter-spacing: 0.03em;
    text-transform: uppercase;
    color: var(--escurel-muted);
    padding: 3px 10px;
    border-bottom: 1px solid var(--escurel-border);
    background: color-mix(in srgb, var(--vscode-editorWidget-background, #F8FAFC) 75%, transparent);
    user-select: none;
  }
  .md pre code {
    background: none;
    padding: 0;
  }
  .md pre.has-lang code {
    display: block;
    padding: 8px 12px;
    overflow-x: auto;
  }
  .md blockquote {
    border-left: 3px solid var(--escurel-border);
    padding-left: 12px;
    color: var(--escurel-muted);
  }
  .md .md-alert {
    --md-alert-color: var(--vscode-editorInfo-foreground, #2563EB);
    margin: 0.75em 0;
    padding: 8px 12px;
    border: 1px solid color-mix(in srgb, var(--md-alert-color) 28%, var(--escurel-border));
    border-left: 3px solid var(--md-alert-color);
    border-radius: 4px;
    background: color-mix(in srgb, var(--md-alert-color) 6%, transparent);
    max-width: 72ch;
  }
  .md .md-alert-note {
    --md-alert-color: var(--vscode-editorInfo-foreground, #2563EB);
  }
  .md .md-alert-tip {
    --md-alert-color: var(--vscode-charts-green, #047857);
  }
  .md .md-alert-important {
    --md-alert-color: var(--vscode-charts-purple, #6D28D9);
  }
  .md .md-alert-warning {
    --md-alert-color: var(--vscode-editorWarning-foreground, #B45309);
  }
  .md .md-alert-caution {
    --md-alert-color: var(--vscode-errorForeground, #B91C1C);
  }
  .md .md-alert-title {
    font-size: 0.78em;
    font-weight: 600;
    letter-spacing: 0.03em;
    text-transform: uppercase;
    color: color-mix(in srgb, var(--md-alert-color) 80%, var(--vscode-foreground, #0F172A));
    margin-bottom: 4px;
  }
  .md .md-alert-body > :first-child {
    margin-top: 0;
  }
  .md .md-alert-body > :last-child {
    margin-bottom: 0;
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
    max-width: 100%;
    background: var(--vscode-editorWidget-background, var(--vscode-editor-background));
  }
  .md figure.anofox-viz img {
    display: block;
    width: 100%;
    max-width: 100%;
    height: auto;
    margin-inline: auto;
    border-radius: 4px;
  }
  .md figure.anofox-viz .viz-active-filters {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    margin-bottom: 8px;
    padding: 6px 8px;
    border: 1px solid var(--escurel-border);
    border-radius: 6px;
    background: var(--vscode-editor-background);
    font-size: 0.8em;
    color: var(--escurel-muted);
  }
  .md figure.anofox-viz .viz-filters-label {
    font-weight: 600;
    color: var(--vscode-foreground);
  }
  .md figure.anofox-viz .viz-filter-pill {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    padding: 1px 7px;
    border-radius: 999px;
    border: 1px solid var(--escurel-border);
    background: var(--vscode-badge-background, var(--vscode-editorWidget-background));
    color: var(--vscode-badge-foreground, var(--vscode-foreground));
  }
  .md figure.anofox-viz .viz-filter-name {
    font-weight: 600;
  }
  .md figure.anofox-viz .viz-filters-note {
    margin-left: auto;
    font-size: 0.92em;
    color: var(--escurel-muted);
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
  .md figure.anofox-viz .viz-footer-meta {
    display: inline-flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    margin-left: auto;
  }
  .md figure.anofox-viz figcaption {
    flex: 1 1 220px;
    margin: 0;
    font-size: 0.85em;
    color: var(--escurel-muted);
    line-height: 1.4;
  }
  .md .viz-badge {
    display: inline-flex;
    align-items: center;
    padding: 1px 7px;
    border-radius: 999px;
    border: 1px solid var(--escurel-border);
    font-size: 0.78em;
    font-weight: 600;
    letter-spacing: 0.01em;
    background: var(--vscode-badge-background, var(--vscode-editorWidget-background));
    color: var(--vscode-badge-foreground, var(--vscode-foreground));
  }
  .md .viz-truncated-badge {
    border-color: var(--vscode-editorWarning-foreground);
    color: color-mix(in srgb, var(--vscode-editorWarning-foreground) 75%, var(--vscode-foreground));
  }
  .md figure.anofox-viz details.viz-sql,
  .md figure.anofox-viz details.viz-a11y-summary {
    margin: 0;
    font-size: 0.8em;
    color: var(--escurel-muted);
  }
  .md figure.anofox-viz details.viz-sql[open] {
    flex: 1 0 100%;
  }
  .md figure.anofox-viz details.viz-a11y-summary {
    margin-top: 6px;
    padding-top: 6px;
    border-top: 1px dashed var(--escurel-border);
  }
  .md figure.anofox-viz details.viz-sql summary,
  .md figure.anofox-viz details.viz-a11y-summary summary {
    cursor: pointer;
    user-select: none;
    border-radius: 3px;
  }
  .md figure.anofox-viz details.viz-sql summary {
    text-align: right;
  }
  .md figure.anofox-viz details.viz-sql summary:focus-visible,
  .md figure.anofox-viz details.viz-a11y-summary summary:focus-visible,
  .md figure.anofox-viz .viz-retry-btn:focus-visible {
    outline: 2px solid var(--vscode-focusBorder);
    outline-offset: 2px;
  }
  .md figure.anofox-viz .viz-a11y-body {
    margin-top: 5px;
    color: var(--vscode-foreground);
    line-height: 1.45;
    white-space: pre-wrap;
  }
  .md figure.anofox-viz details.viz-sql pre {
    margin: 6px 0 0;
    font-size: 0.92em;
  }
  .md figure.anofox-viz-error {
    border-color: var(--vscode-errorForeground);
    border-left-width: 3px;
  }
  .md .viz-error-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 8px;
    margin-bottom: 6px;
  }
  .md .viz-error-icon {
    display: inline-flex;
    color: var(--vscode-errorForeground);
  }
  .md .viz-error-badge {
    border-color: var(--vscode-errorForeground);
    color: var(--vscode-errorForeground);
  }
  .md .viz-retry-btn {
    margin-left: auto;
    font: inherit;
    font-size: 0.8em;
    font-weight: 600;
    padding: 2px 9px;
    border-radius: 5px;
    border: 1px solid var(--escurel-border);
    background: var(--vscode-button-secondaryBackground);
    color: var(--vscode-button-secondaryForeground);
    cursor: pointer;
  }
  .md .viz-error-msg {
    color: var(--vscode-errorForeground);
    font-size: 0.9em;
  }
  .md .viz-pending-msg {
    color: var(--escurel-muted);
    font-size: 0.9em;
  }
  @media print {
    .md figure.anofox-viz {
      break-inside: avoid;
      page-break-inside: avoid;
      background: #FFFFFF;
      border-color: #CBD5E1;
      box-shadow: none;
    }
    .md figure.anofox-viz[data-viz-kind="dashboard"],
    .md figure.anofox-viz[data-viz-kind="table"] {
      break-inside: auto;
      page-break-inside: auto;
    }
    .md .viz-retry-btn {
      display: none;
    }
  }
  .md .md-table-wrap,
  .md .table-wrap {
    overflow-x: auto;
    margin: 0.75em 0;
    border: 1px solid var(--escurel-border);
    border-radius: 6px;
  }
  .md table {
    border-collapse: collapse;
    width: 100%;
    min-width: 40%;
    font-size: 0.94em;
  }
  .md th,
  .md td {
    border-bottom: 1px solid var(--escurel-border);
    border-right: 1px solid color-mix(in srgb, var(--escurel-border) 55%, transparent);
    padding: 7px 12px;
    text-align: left;
    vertical-align: top;
  }
  .md th:last-child,
  .md td:last-child {
    border-right: 0;
  }
  .md tbody tr:last-child td {
    border-bottom: 0;
  }
  .md th {
    font-weight: 600;
    color: var(--vscode-foreground, #0F172A);
    background: var(--vscode-editorWidget-background, #F8FAFC);
    white-space: nowrap;
  }
  .md tbody tr:nth-child(even) td {
    background: color-mix(in srgb, var(--vscode-editorWidget-background, #F8FAFC) 45%, transparent);
  }
  .md th strong,
  .md td strong {
    font-weight: 600;
    color: var(--vscode-foreground, #0F172A);
  }
  .md .align-right {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .md .align-center {
    text-align: center;
  }
`;export{cr as a,L as b,v as c,R as d,D as e,w as f,H as g,zr as h,Tr as i,Ir as j,Ye as k,Br as l,ze as m,cn as n,dn as o,Ie as p,pn as q,fn as r,mn as s,bt as t,gn as u,vn as v,Ae as w,et as x,wn as y,_n as z};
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

@lit/reactive-element/decorators/custom-element.js:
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
*/
