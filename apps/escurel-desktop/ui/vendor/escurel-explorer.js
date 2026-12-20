var rr=Object.defineProperty;var nr=Object.getOwnPropertyDescriptor;var h=(n,t,e,r)=>{for(var s=r>1?void 0:r?nr(t,e):t,i=n.length-1,a;i>=0;i--)(a=n[i])&&(s=(r?a(t,e,s):a(s))||s);return r&&s&&rr(t,e,s),s};var te=globalThis,re=te.ShadowRoot&&(te.ShadyCSS===void 0||te.ShadyCSS.nativeShadow)&&"adoptedStyleSheets"in Document.prototype&&"replace"in CSSStyleSheet.prototype,$e=Symbol(),ze=new WeakMap,V=class{constructor(t,e,r){if(this._$cssResult$=!0,r!==$e)throw Error("CSSResult is not constructable. Use `unsafeCSS` or `css` instead.");this.cssText=t,this.t=e}get styleSheet(){let t=this.o,e=this.t;if(re&&t===void 0){let r=e!==void 0&&e.length===1;r&&(t=ze.get(e)),t===void 0&&((this.o=t=new CSSStyleSheet).replaceSync(this.cssText),r&&ze.set(e,t))}return t}toString(){return this.cssText}},je=n=>new V(typeof n=="string"?n:n+"",void 0,$e),k=(n,...t)=>{let e=n.length===1?n[0]:t.reduce((r,s,i)=>r+(a=>{if(a._$cssResult$===!0)return a.cssText;if(typeof a=="number")return a;throw Error("Value passed to 'css' function must be a 'css' function result: "+a+". Use 'unsafeCSS' to pass non-literal values, but take care to ensure page security.")})(s)+n[i+1],n[0]);return new V(e,n,$e)},qe=(n,t)=>{if(re)n.adoptedStyleSheets=t.map(e=>e instanceof CSSStyleSheet?e:e.styleSheet);else for(let e of t){let r=document.createElement("style"),s=te.litNonce;s!==void 0&&r.setAttribute("nonce",s),r.textContent=e.cssText,n.appendChild(r)}},_e=re?n=>n:n=>n instanceof CSSStyleSheet?(t=>{let e="";for(let r of t.cssRules)e+=r.cssText;return je(e)})(n):n;var{is:sr,defineProperty:ir,getOwnPropertyDescriptor:or,getOwnPropertyNames:ar,getOwnPropertySymbols:lr,getPrototypeOf:dr}=Object,ne=globalThis,Ye=ne.trustedTypes,cr=Ye?Ye.emptyScript:"",ur=ne.reactiveElementPolyfillSupport,z=(n,t)=>n,j={toAttribute(n,t){switch(t){case Boolean:n=n?cr:null;break;case Object:case Array:n=n==null?n:JSON.stringify(n)}return n},fromAttribute(n,t){let e=n;switch(t){case Boolean:e=n!==null;break;case Number:e=n===null?null:Number(n);break;case Object:case Array:try{e=JSON.parse(n)}catch{e=null}}return e}},se=(n,t)=>!sr(n,t),Ge={attribute:!0,type:String,converter:j,reflect:!1,useDefault:!1,hasChanged:se};Symbol.metadata??=Symbol("metadata"),ne.litPropertyMetadata??=new WeakMap;var _=class extends HTMLElement{static addInitializer(t){this._$Ei(),(this.l??=[]).push(t)}static get observedAttributes(){return this.finalize(),this._$Eh&&[...this._$Eh.keys()]}static createProperty(t,e=Ge){if(e.state&&(e.attribute=!1),this._$Ei(),this.prototype.hasOwnProperty(t)&&((e=Object.create(e)).wrapped=!0),this.elementProperties.set(t,e),!e.noAccessor){let r=Symbol(),s=this.getPropertyDescriptor(t,r,e);s!==void 0&&ir(this.prototype,t,s)}}static getPropertyDescriptor(t,e,r){let{get:s,set:i}=or(this.prototype,t)??{get(){return this[e]},set(a){this[e]=a}};return{get:s,set(a){let l=s?.call(this);i?.call(this,a),this.requestUpdate(t,l,r)},configurable:!0,enumerable:!0}}static getPropertyOptions(t){return this.elementProperties.get(t)??Ge}static _$Ei(){if(this.hasOwnProperty(z("elementProperties")))return;let t=dr(this);t.finalize(),t.l!==void 0&&(this.l=[...t.l]),this.elementProperties=new Map(t.elementProperties)}static finalize(){if(this.hasOwnProperty(z("finalized")))return;if(this.finalized=!0,this._$Ei(),this.hasOwnProperty(z("properties"))){let e=this.properties,r=[...ar(e),...lr(e)];for(let s of r)this.createProperty(s,e[s])}let t=this[Symbol.metadata];if(t!==null){let e=litPropertyMetadata.get(t);if(e!==void 0)for(let[r,s]of e)this.elementProperties.set(r,s)}this._$Eh=new Map;for(let[e,r]of this.elementProperties){let s=this._$Eu(e,r);s!==void 0&&this._$Eh.set(s,e)}this.elementStyles=this.finalizeStyles(this.styles)}static finalizeStyles(t){let e=[];if(Array.isArray(t)){let r=new Set(t.flat(1/0).reverse());for(let s of r)e.unshift(_e(s))}else t!==void 0&&e.push(_e(t));return e}static _$Eu(t,e){let r=e.attribute;return r===!1?void 0:typeof r=="string"?r:typeof t=="string"?t.toLowerCase():void 0}constructor(){super(),this._$Ep=void 0,this.isUpdatePending=!1,this.hasUpdated=!1,this._$Em=null,this._$Ev()}_$Ev(){this._$ES=new Promise(t=>this.enableUpdating=t),this._$AL=new Map,this._$E_(),this.requestUpdate(),this.constructor.l?.forEach(t=>t(this))}addController(t){(this._$EO??=new Set).add(t),this.renderRoot!==void 0&&this.isConnected&&t.hostConnected?.()}removeController(t){this._$EO?.delete(t)}_$E_(){let t=new Map,e=this.constructor.elementProperties;for(let r of e.keys())this.hasOwnProperty(r)&&(t.set(r,this[r]),delete this[r]);t.size>0&&(this._$Ep=t)}createRenderRoot(){let t=this.shadowRoot??this.attachShadow(this.constructor.shadowRootOptions);return qe(t,this.constructor.elementStyles),t}connectedCallback(){this.renderRoot??=this.createRenderRoot(),this.enableUpdating(!0),this._$EO?.forEach(t=>t.hostConnected?.())}enableUpdating(t){}disconnectedCallback(){this._$EO?.forEach(t=>t.hostDisconnected?.())}attributeChangedCallback(t,e,r){this._$AK(t,r)}_$ET(t,e){let r=this.constructor.elementProperties.get(t),s=this.constructor._$Eu(t,r);if(s!==void 0&&r.reflect===!0){let i=(r.converter?.toAttribute!==void 0?r.converter:j).toAttribute(e,r.type);this._$Em=t,i==null?this.removeAttribute(s):this.setAttribute(s,i),this._$Em=null}}_$AK(t,e){let r=this.constructor,s=r._$Eh.get(t);if(s!==void 0&&this._$Em!==s){let i=r.getPropertyOptions(s),a=typeof i.converter=="function"?{fromAttribute:i.converter}:i.converter?.fromAttribute!==void 0?i.converter:j;this._$Em=s;let l=a.fromAttribute(e,i.type);this[s]=l??this._$Ej?.get(s)??l,this._$Em=null}}requestUpdate(t,e,r,s=!1,i){if(t!==void 0){let a=this.constructor;if(s===!1&&(i=this[t]),r??=a.getPropertyOptions(t),!((r.hasChanged??se)(i,e)||r.useDefault&&r.reflect&&i===this._$Ej?.get(t)&&!this.hasAttribute(a._$Eu(t,r))))return;this.C(t,e,r)}this.isUpdatePending===!1&&(this._$ES=this._$EP())}C(t,e,{useDefault:r,reflect:s,wrapped:i},a){r&&!(this._$Ej??=new Map).has(t)&&(this._$Ej.set(t,a??e??this[t]),i!==!0||a!==void 0)||(this._$AL.has(t)||(this.hasUpdated||r||(e=void 0),this._$AL.set(t,e)),s===!0&&this._$Em!==t&&(this._$Eq??=new Set).add(t))}async _$EP(){this.isUpdatePending=!0;try{await this._$ES}catch(e){Promise.reject(e)}let t=this.scheduleUpdate();return t!=null&&await t,!this.isUpdatePending}scheduleUpdate(){return this.performUpdate()}performUpdate(){if(!this.isUpdatePending)return;if(!this.hasUpdated){if(this.renderRoot??=this.createRenderRoot(),this._$Ep){for(let[s,i]of this._$Ep)this[s]=i;this._$Ep=void 0}let r=this.constructor.elementProperties;if(r.size>0)for(let[s,i]of r){let{wrapped:a}=i,l=this[s];a!==!0||this._$AL.has(s)||l===void 0||this.C(s,void 0,i,l)}}let t=!1,e=this._$AL;try{t=this.shouldUpdate(e),t?(this.willUpdate(e),this._$EO?.forEach(r=>r.hostUpdate?.()),this.update(e)):this._$EM()}catch(r){throw t=!1,this._$EM(),r}t&&this._$AE(e)}willUpdate(t){}_$AE(t){this._$EO?.forEach(e=>e.hostUpdated?.()),this.hasUpdated||(this.hasUpdated=!0,this.firstUpdated(t)),this.updated(t)}_$EM(){this._$AL=new Map,this.isUpdatePending=!1}get updateComplete(){return this.getUpdateComplete()}getUpdateComplete(){return this._$ES}shouldUpdate(t){return!0}update(t){this._$Eq&&=this._$Eq.forEach(e=>this._$ET(e,this[e])),this._$EM()}updated(t){}firstUpdated(t){}};_.elementStyles=[],_.shadowRootOptions={mode:"open"},_[z("elementProperties")]=new Map,_[z("finalized")]=new Map,ur?.({ReactiveElement:_}),(ne.reactiveElementVersions??=[]).push("2.1.2");var Fe=globalThis,Ze=n=>n,ie=Fe.trustedTypes,Je=ie?ie.createPolicy("lit-html",{createHTML:n=>n}):void 0,rt="$lit$",E=`lit$${Math.random().toFixed(9).slice(2)}$`,nt="?"+E,pr=`<${nt}>`,I=document,Y=()=>I.createComment(""),G=n=>n===null||typeof n!="object"&&typeof n!="function",Me=Array.isArray,hr=n=>Me(n)||typeof n?.[Symbol.iterator]=="function",Se=`[ 	
\f\r]`,q=/<(?:(!--|\/[^a-zA-Z])|(\/?[a-zA-Z][^>\s]*)|(\/?$))/g,Qe=/-->/g,Xe=/>/g,F=RegExp(`>|${Se}(?:([^\\s"'>=/]+)(${Se}*=${Se}*(?:[^ 	
\f\r"'\`<>=]|("|')|))|$)`,"g"),Ke=/'/g,et=/"/g,st=/^(?:script|style|textarea|title)$/i,Ie=n=>(t,...e)=>({_$litType$:n,strings:t,values:e}),o=Ie(1),O=Ie(2),An=Ie(3),P=Symbol.for("lit-noChange"),c=Symbol.for("lit-nothing"),tt=new WeakMap,M=I.createTreeWalker(I,129);function it(n,t){if(!Me(n)||!n.hasOwnProperty("raw"))throw Error("invalid template strings array");return Je!==void 0?Je.createHTML(t):t}var gr=(n,t)=>{let e=n.length-1,r=[],s,i=t===2?"<svg>":t===3?"<math>":"",a=q;for(let l=0;l<e;l++){let d=n[l],u,p,g=-1,x=0;for(;x<d.length&&(a.lastIndex=x,p=a.exec(d),p!==null);)x=a.lastIndex,a===q?p[1]==="!--"?a=Qe:p[1]!==void 0?a=Xe:p[2]!==void 0?(st.test(p[2])&&(s=RegExp("</"+p[2],"g")),a=F):p[3]!==void 0&&(a=F):a===F?p[0]===">"?(a=s??q,g=-1):p[1]===void 0?g=-2:(g=a.lastIndex-p[2].length,u=p[1],a=p[3]===void 0?F:p[3]==='"'?et:Ke):a===et||a===Ke?a=F:a===Qe||a===Xe?a=q:(a=F,s=void 0);let v=a===F&&n[l+1].startsWith("/>")?" ":"";i+=a===q?d+pr:g>=0?(r.push(u),d.slice(0,g)+rt+d.slice(g)+E+v):d+E+(g===-2?l:v)}return[it(n,i+(n[e]||"<?>")+(t===2?"</svg>":t===3?"</math>":"")),r]},Z=class n{constructor({strings:t,_$litType$:e},r){let s;this.parts=[];let i=0,a=0,l=t.length-1,d=this.parts,[u,p]=gr(t,e);if(this.el=n.createElement(u,r),M.currentNode=this.el.content,e===2||e===3){let g=this.el.content.firstChild;g.replaceWith(...g.childNodes)}for(;(s=M.nextNode())!==null&&d.length<l;){if(s.nodeType===1){if(s.hasAttributes())for(let g of s.getAttributeNames())if(g.endsWith(rt)){let x=p[a++],v=s.getAttribute(g).split(E),R=/([.?@])?(.*)/.exec(x);d.push({type:1,index:i,name:R[2],strings:v,ctor:R[1]==="."?Ee:R[1]==="?"?Te:R[1]==="@"?Ce:H}),s.removeAttribute(g)}else g.startsWith(E)&&(d.push({type:6,index:i}),s.removeAttribute(g));if(st.test(s.tagName)){let g=s.textContent.split(E),x=g.length-1;if(x>0){s.textContent=ie?ie.emptyScript:"";for(let v=0;v<x;v++)s.append(g[v],Y()),M.nextNode(),d.push({type:2,index:++i});s.append(g[x],Y())}}}else if(s.nodeType===8)if(s.data===nt)d.push({type:2,index:i});else{let g=-1;for(;(g=s.data.indexOf(E,g+1))!==-1;)d.push({type:7,index:i}),g+=E.length-1}i++}}static createElement(t,e){let r=I.createElement("template");return r.innerHTML=t,r}};function N(n,t,e=n,r){if(t===P)return t;let s=r!==void 0?e._$Co?.[r]:e._$Cl,i=G(t)?void 0:t._$litDirective$;return s?.constructor!==i&&(s?._$AO?.(!1),i===void 0?s=void 0:(s=new i(n),s._$AT(n,e,r)),r!==void 0?(e._$Co??=[])[r]=s:e._$Cl=s),s!==void 0&&(t=N(n,s._$AS(n,t.values),s,r)),t}var Ae=class{constructor(t,e){this._$AV=[],this._$AN=void 0,this._$AD=t,this._$AM=e}get parentNode(){return this._$AM.parentNode}get _$AU(){return this._$AM._$AU}u(t){let{el:{content:e},parts:r}=this._$AD,s=(t?.creationScope??I).importNode(e,!0);M.currentNode=s;let i=M.nextNode(),a=0,l=0,d=r[0];for(;d!==void 0;){if(a===d.index){let u;d.type===2?u=new J(i,i.nextSibling,this,t):d.type===1?u=new d.ctor(i,d.name,d.strings,this,t):d.type===6&&(u=new Re(i,this,t)),this._$AV.push(u),d=r[++l]}a!==d?.index&&(i=M.nextNode(),a++)}return M.currentNode=I,s}p(t){let e=0;for(let r of this._$AV)r!==void 0&&(r.strings!==void 0?(r._$AI(t,r,e),e+=r.strings.length-2):r._$AI(t[e])),e++}},J=class n{get _$AU(){return this._$AM?._$AU??this._$Cv}constructor(t,e,r,s){this.type=2,this._$AH=c,this._$AN=void 0,this._$AA=t,this._$AB=e,this._$AM=r,this.options=s,this._$Cv=s?.isConnected??!0}get parentNode(){let t=this._$AA.parentNode,e=this._$AM;return e!==void 0&&t?.nodeType===11&&(t=e.parentNode),t}get startNode(){return this._$AA}get endNode(){return this._$AB}_$AI(t,e=this){t=N(this,t,e),G(t)?t===c||t==null||t===""?(this._$AH!==c&&this._$AR(),this._$AH=c):t!==this._$AH&&t!==P&&this._(t):t._$litType$!==void 0?this.$(t):t.nodeType!==void 0?this.T(t):hr(t)?this.k(t):this._(t)}O(t){return this._$AA.parentNode.insertBefore(t,this._$AB)}T(t){this._$AH!==t&&(this._$AR(),this._$AH=this.O(t))}_(t){this._$AH!==c&&G(this._$AH)?this._$AA.nextSibling.data=t:this.T(I.createTextNode(t)),this._$AH=t}$(t){let{values:e,_$litType$:r}=t,s=typeof r=="number"?this._$AC(t):(r.el===void 0&&(r.el=Z.createElement(it(r.h,r.h[0]),this.options)),r);if(this._$AH?._$AD===s)this._$AH.p(e);else{let i=new Ae(s,this),a=i.u(this.options);i.p(e),this.T(a),this._$AH=i}}_$AC(t){let e=tt.get(t.strings);return e===void 0&&tt.set(t.strings,e=new Z(t)),e}k(t){Me(this._$AH)||(this._$AH=[],this._$AR());let e=this._$AH,r,s=0;for(let i of t)s===e.length?e.push(r=new n(this.O(Y()),this.O(Y()),this,this.options)):r=e[s],r._$AI(i),s++;s<e.length&&(this._$AR(r&&r._$AB.nextSibling,s),e.length=s)}_$AR(t=this._$AA.nextSibling,e){for(this._$AP?.(!1,!0,e);t!==this._$AB;){let r=Ze(t).nextSibling;Ze(t).remove(),t=r}}setConnected(t){this._$AM===void 0&&(this._$Cv=t,this._$AP?.(t))}},H=class{get tagName(){return this.element.tagName}get _$AU(){return this._$AM._$AU}constructor(t,e,r,s,i){this.type=1,this._$AH=c,this._$AN=void 0,this.element=t,this.name=e,this._$AM=s,this.options=i,r.length>2||r[0]!==""||r[1]!==""?(this._$AH=Array(r.length-1).fill(new String),this.strings=r):this._$AH=c}_$AI(t,e=this,r,s){let i=this.strings,a=!1;if(i===void 0)t=N(this,t,e,0),a=!G(t)||t!==this._$AH&&t!==P,a&&(this._$AH=t);else{let l=t,d,u;for(t=i[0],d=0;d<i.length-1;d++)u=N(this,l[r+d],e,d),u===P&&(u=this._$AH[d]),a||=!G(u)||u!==this._$AH[d],u===c?t=c:t!==c&&(t+=(u??"")+i[d+1]),this._$AH[d]=u}a&&!s&&this.j(t)}j(t){t===c?this.element.removeAttribute(this.name):this.element.setAttribute(this.name,t??"")}},Ee=class extends H{constructor(){super(...arguments),this.type=3}j(t){this.element[this.name]=t===c?void 0:t}},Te=class extends H{constructor(){super(...arguments),this.type=4}j(t){this.element.toggleAttribute(this.name,!!t&&t!==c)}},Ce=class extends H{constructor(t,e,r,s,i){super(t,e,r,s,i),this.type=5}_$AI(t,e=this){if((t=N(this,t,e,0)??c)===P)return;let r=this._$AH,s=t===c&&r!==c||t.capture!==r.capture||t.once!==r.once||t.passive!==r.passive,i=t!==c&&(r===c||s);s&&this.element.removeEventListener(this.name,this,r),i&&this.element.addEventListener(this.name,this,t),this._$AH=t}handleEvent(t){typeof this._$AH=="function"?this._$AH.call(this.options?.host??this.element,t):this._$AH.handleEvent(t)}},Re=class{constructor(t,e,r){this.element=t,this.type=6,this._$AN=void 0,this._$AM=e,this.options=r}get _$AU(){return this._$AM._$AU}_$AI(t){N(this,t)}};var mr=Fe.litHtmlPolyfillSupport;mr?.(Z,J),(Fe.litHtmlVersions??=[]).push("3.3.3");var ot=(n,t,e)=>{let r=e?.renderBefore??t,s=r._$litPart$;if(s===void 0){let i=e?.renderBefore??null;r._$litPart$=s=new J(t.insertBefore(Y(),i),i,void 0,e??{})}return s._$AI(n),s};var Pe=globalThis,b=class extends _{constructor(){super(...arguments),this.renderOptions={host:this},this._$Do=void 0}createRenderRoot(){let t=super.createRenderRoot();return this.renderOptions.renderBefore??=t.firstChild,t}update(t){let e=this.render();this.hasUpdated||(this.renderOptions.isConnected=this.isConnected),super.update(t),this._$Do=ot(e,this.renderRoot,this.renderOptions)}connectedCallback(){super.connectedCallback(),this._$Do?.setConnected(!0)}disconnectedCallback(){super.disconnectedCallback(),this._$Do?.setConnected(!1)}render(){return P}};b._$litElement$=!0,b.finalized=!0,Pe.litElementHydrateSupport?.({LitElement:b});var fr=Pe.litElementPolyfillSupport;fr?.({LitElement:b});(Pe.litElementVersions??=[]).push("4.2.2");var $=k`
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
`,oe=k`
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
`,at=k`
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
`;var vr=Object.freeze({"--vscode-font-family":'system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif',"--vscode-font-size":"13px","--vscode-editor-font-family":"ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace","--vscode-editor-background":"#FFFFFF","--vscode-sideBar-background":"#F8FAFC","--vscode-editorWidget-background":"#F8FAFC","--vscode-menu-background":"#FFFFFF","--vscode-menu-foreground":"#0F172A","--vscode-menu-border":"#E2E8F0","--vscode-menu-selectionBackground":"#F1F5F9","--vscode-menu-selectionForeground":"#0F172A","--vscode-foreground":"#0F172A","--vscode-descriptionForeground":"#475569","--vscode-widget-border":"#E2E8F0","--vscode-panel-border":"#E2E8F0","--vscode-focusBorder":"#0B4F4A","--vscode-button-background":"#0B4F4A","--vscode-button-foreground":"#FFFFFF","--vscode-button-hoverBackground":"#093E3A","--vscode-button-secondaryBackground":"#F8FAFC","--vscode-button-secondaryForeground":"#0F172A","--vscode-button-secondaryHoverBackground":"#E2E8F0","--vscode-badge-background":"#F1F5F9","--vscode-badge-foreground":"#0F172A","--vscode-input-background":"#FFFFFF","--vscode-input-foreground":"#0F172A","--vscode-input-border":"#CBD5E1","--vscode-list-hoverBackground":"#F1F5F9","--vscode-editor-inactiveSelectionBackground":"#E2E8F0","--vscode-textLink-foreground":"#0B4F4A","--vscode-textLink-activeForeground":"#093E3A","--vscode-textBlockQuote-background":"#F8FAFC","--vscode-textCodeBlock-background":"#F8FAFC","--vscode-charts-purple":"#6D28D9","--vscode-charts-blue":"#0B4F4A","--vscode-charts-orange":"#B45309","--vscode-charts-green":"#047857","--vscode-errorForeground":"#B91C1C","--vscode-editorWarning-foreground":"#B45309","--vscode-editorInfo-foreground":"#0B4F4A","--vscode-widget-shadow":"rgba(15, 23, 42, 0.08)"}),Un=`:root {
${Object.entries(vr).map(([n,t])=>`  ${n}: ${t};`).join(`
`)}
}`;function lt(n){if(n&&typeof n=="object"){let t=n;if(t.isError){let r=(Array.isArray(t.content)?t.content:[]).find(s=>typeof s=="object"&&s!==null&&"text"in s&&typeof s.text=="string");throw new Error(r?.text??"MCP tool call failed")}if("structuredContent"in t&&t.structuredContent!==void 0)return t.structuredContent;if(Array.isArray(t.content)){let e=t.content.find(r=>typeof r=="object"&&r!==null&&"text"in r&&typeof r.text=="string");if(e)try{return JSON.parse(e.text)}catch{return e.text}}}return n}function dt(n,t,e){let r={skill_id:n};if(t&&(r.cursor=t),e){let s=Object.entries(e);s[0]&&(r.frontmatter_key=s[0][0],r.frontmatter_value=s[0][1])}return r}function ct(n="both"){return n==="inbound"||n==="in"?"in":n==="outbound"||n==="out"?"out":"both"}function ut(n,t){if(t&&typeof t=="object"){let e=t;if(Array.isArray(e.edges)){let i=[],a=[];for(let l of e.edges){if(!l||typeof l!="object")continue;let d=typeof l.src_page=="string"?l.src_page:void 0,u=typeof l.dst_page=="string"?l.dst_page:void 0,p=typeof l.link_skill=="string"?l.link_skill:void 0;u===n&&d&&d!==n?i.push({page_id:d,skill:p,direction:"inbound",link_type:"wikilink"}):d===n&&u?a.push({page_id:u,skill:p,direction:"outbound",link_type:"wikilink"}):d&&d!==n?i.push({page_id:d,skill:p,direction:"inbound",link_type:"wikilink"}):u&&u!==n&&a.push({page_id:u,skill:p,direction:"outbound",link_type:"wikilink"})}return{page_id:n,inbound:i,outbound:a}}let r=Array.isArray(e.inbound)?e.inbound:Array.isArray(e.backlinks)?e.backlinks:[],s=Array.isArray(e.outbound)?e.outbound:Array.isArray(e.links)?e.links:[];return{page_id:typeof e.page_id=="string"?e.page_id:n,inbound:r,outbound:s}}return{page_id:n,inbound:[],outbound:[]}}function br(){let t=globalThis.__TAURI__?.core?.invoke;if(!t)throw new Error("window.__TAURI__.core.invoke is not available");return t}var ae=class{constructor(t){this.workspace=t.workspace,this.invoke=t.invoke??br()}async callTool(t,e={}){let r=await this.invoke("mcp_call_cmd",{workspace:this.workspace,method:"tools/call",params:{name:t,arguments:e}});return lt(r)}whoami(){return this.callTool("whoami")}async listTools(){let t=await this.invoke("mcp_call_cmd",{workspace:this.workspace,method:"tools/list",params:{}});return Array.isArray(t)?t:(t?.tools??[]).map(e=>e.name)}async listSkills(){let t=await this.callTool("list_skills");return Array.isArray(t)?t:t?.skills??[]}listInstances(t,e,r){return this.callTool("list_instances",dt(t,e,r))}expand(t,e,r){let s={page_id:t};return e!==void 0&&(s.full=e),r!==void 0&&(s.raw=r),this.callTool("expand",s)}search(t){return this.callTool("search",{q:t})}resolve(t){return this.callTool("resolve",{wikilink:t})}async neighbours(t,e="both"){let r=await this.callTool("neighbours",{page_id:t,direction:ct(e)});return ut(t,r)}updatePage(t,e,r,s){return this.callTool("update_page",{page_id:t,content:e,base_sha256:r})}deletePage(t){return this.callTool("delete_page",{page_id:t})}async listDrafts(){let t=await this.callTool("list_drafts");return Array.isArray(t)?t:t?.drafts??[]}async getDraft(t){let e=await this.callTool("get_draft",{draft_id:t});return"draft"in e?e.draft:e}promoteDraft(t){return this.callTool("promote_draft",{draft_id:t})}discardDraft(t){return this.callTool("discard_draft",{draft_id:t})}};var kr={attribute:!0,type:String,converter:j,reflect:!1,hasChanged:se},yr=(n=kr,t,e)=>{let{kind:r,metadata:s}=e,i=globalThis.litPropertyMetadata.get(s);if(i===void 0&&globalThis.litPropertyMetadata.set(s,i=new Map),r==="setter"&&((n=Object.create(n)).wrapped=!0),i.set(e.name,n),r==="accessor"){let{name:a}=e;return{set(l){let d=t.get.call(this);t.set.call(this,l),this.requestUpdate(a,d,n,!0,l)},init(l){return l!==void 0&&this.C(a,void 0,n,l),l}}}if(r==="setter"){let{name:a}=e;return function(l){let d=this[a];t.call(this,l),this.requestUpdate(a,d,n,!0,l)}}throw Error("Unsupported decorator location: "+r)};function f(n){return(t,e)=>typeof e=="object"?yr(n,t,e):((r,s,i)=>{let a=s.hasOwnProperty(i);return s.constructor.createProperty(i,r),a?Object.getOwnPropertyDescriptor(s,i):void 0})(n,t,e)}function y(n){return f({...n,state:!0,attribute:!1})}function wr(n,t){return t&&(n===9||n===10)?!1:n<=31||n>=127&&n<=159||n>=8203&&n<=8207||n>=8234&&n<=8238||n>=8288&&n<=8292||n>=8294&&n<=8297||n===65279}function pt(n,t){let e="";for(let r of n)wr(r.codePointAt(0),t)||(e+=r);return e}function m(n,t=400){n.length>t*8&&(n=n.slice(0,t*8));let e=pt(n.replace(/[\t\n\r]+/g," "),!1).replace(/\s+/g," ").trim(),r=[...e];return r.length<=t?e:`${r.slice(0,t-1).join("")}\u2026`}function ht(n,t=4e3){n.length>t*4&&(n=n.slice(0,t*4));let e=[...pt(n.replace(/\r\n?/g,`
`),!0)];return e.length<=t?e.join(""):e.slice(0,t).join("")}function de(n){let t=[];for(let e of n??[])e.kind!=="event"||!e.event||!e.label.trim()||t.push({skill:m(e.event,100),label:m(e.label,80)});return t}var gt=200,xr=40,Oe=500,$r=100,_r=50,Sr=4e3;function ue(n){return n==null?"":typeof n=="string"?m(n,Oe):typeof n=="number"||typeof n=="boolean"?String(n):m(JSON.stringify(n)??"",Oe)}var ce=n=>n&&typeof n=="object"&&!Array.isArray(n)?n:void 0;function Ar(n){let t=ce(n);return t?{code:typeof t.code=="string"?t.code:"source_unavailable",message:typeof t.message=="string"?m(t.message,Oe):ue(n)}:{code:"source_unavailable",message:ue(n)}}function mt(n,t){if(t==="document"){let i=n.blocks??[],a=i.slice(0,_r).map(d=>({anchor:m(String(d.anchor),80),text:ht(String(d.content),Sr)})),l=typeof n.chunks_total=="number"?n.chunks_total:i.length;return{kind:"document",readOnly:!0,chunks:a,total:l,truncated:n.chunks_truncated===!0||l>a.length}}let e=ce(n.backend_projection);if(!e)return;let r=typeof e.view=="string"?e.view:typeof e.source=="string"?e.source:"";if(e.issue!==void 0)return{kind:"issue",readOnly:!0,source:r,...Ar(e.issue)};if(Array.isArray(e.rows)){let i=e.rows.length>gt,a=e.rows.slice(0,gt).map(d=>ce(d)??{}),l=[];for(let d of a)for(let u of Object.keys(d))l.length<xr&&!l.includes(u)&&l.push(u);return{kind:"rows",readOnly:!0,source:r,columns:l.map(d=>m(d,80)),rows:a.map(d=>l.map(u=>ue(d[u]))),truncated:e.truncated===!0||i}}let s=ce(e.fields);if(s)return{kind:"fields",readOnly:!0,source:r,fields:Object.entries(s).slice(0,$r).map(([i,a])=>({name:m(i,80),value:ue(a)}))}}function pe(n){switch(n){case"markdown":return"Pages in this knowledge base";case"sql_view":return"SQL table";case"openapi":return"REST API";case"mcp":return"MCP tool";case"document":return"Uploaded documents";default:return n}}function ft(n){let t=/^P(?:(\d+)Y)?(?:(\d+)M)?(?:(\d+)W)?(?:(\d+)D)?(?:T(?:(\d+)H)?(?:(\d+)M)?)?$/.exec(n.trim());if(!t||n.trim()==="P"||n.trim().endsWith("T"))return;let r=["year","month","week","day","hour","minute"].map((s,i)=>{let a=Number(t[i+1]??0);return a>0?`${a} ${s}${a===1?"":"s"}`:""}).filter(Boolean);return r.length?r.join(" "):void 0}var he=864e5;function Er(n){let t=/^P(?:(\d+)Y)?(?:(\d+)M)?(?:(\d+)W)?(?:(\d+)D)?(?:T(?:(\d+)H)?(?:(\d+)M)?(?:(\d+)S)?)?$/.exec(n.trim());if(!t||n.trim()==="P"||n.trim().endsWith("T"))return;let e=r=>Number(t[r]??0);return e(1)*365*he+e(2)*30*he+e(3)*7*he+e(4)*he+e(5)*36e5+e(6)*6e4+e(7)*1e3}var bt=/^\d{4}-\d{2}-\d{2}$/,vt=n=>{if(!n)return;let t=Date.parse(bt.test(n.trim())?`${n.trim()}T00:00:00Z`:n);return Number.isNaN(t)?void 0:t};function ge(n,t){let e=[],r=p=>typeof p=="string"?m(p,80):"",s=r(n.verified),i=r(n.generated),a=r(n.status),l=r(n.stale_after),d=!1;if(l){let p=Er(l),g=vt(s);if(p!==void 0&&g!==void 0)d=g+p<t;else if(p===void 0){let x=vt(l);x!==void 0&&(d=x<t)}}d&&e.push("stale"),s&&e.push(`verified ${s}`),i&&e.push(bt.test(i)?`generated ${i}`:`generated by ${i}`),a&&e.push(`status ${a}`),l&&e.push(`stale after ${ft(l)??l}`);let u=Array.isArray(n.sources)?n.sources.length:0;return u&&e.push(`${u} ${u===1?"source":"sources"}`),{facts:e,stale:d}}var me=n=>typeof n=="object"&&n!==null&&!Array.isArray(n);function kt(n){if(!me(n)||n.instances!=="rows")return;let t=me(n.linked)?n.linked:{},e=me(n.issue)?n.issue:typeof n.issue=="string"?{code:"source_unavailable",message:n.issue}:void 0,r={sourceFields:me(n.source)?Object.keys(n.source):[],linked:{enabled:t.enabled===!0,exists:t.exists===!0,orphan:t.orphan===!0}};return typeof n.fetched_at=="string"&&(r.fetchedAt=n.fetched_at),n.trust==="external"&&(r.external=n.kind==="mcp"?"MCP":"REST"),(n.trust==="external"||n.writable_via==="write_back")&&(typeof n.etag=="string"&&(r.etag=n.etag),Array.isArray(n.writable_columns)&&(r.writableColumns=n.writable_columns.filter(s=>typeof s=="string"))),e&&typeof e.code=="string"&&typeof e.message=="string"&&(r.issue={code:e.code,message:e.message}),r}function yt(n,t){if(!n)return!1;if(n.sourceFields.includes(t.name))return!0;let e=n.issue?.code==="source_unavailable"&&n.sourceFields.length===0,r=t.value===void 0||t.value===null||t.display==="";return e&&r}var Tr=new Set(["kind","type","skill","id","backend_ref"]),Cr=["title","name","subject","label"];function fe(n){let t=n.replace(/[-_]+/g," ").trim();return t.charAt(0).toUpperCase()+t.slice(1)}function De(n,t,e=Date.now()){let r=n.frontmatter??{},s=ge(t,e),i=n.page?.slug??n.page?.page_id.split("/").pop()?.replace(/\.md$/,"")??"",a=Cr.map(v=>r[v]).find(v=>typeof v=="string"&&v.trim())??i,d=(t.fields?.length?t.fields:Object.keys(r).filter(v=>!Tr.has(v)).map(v=>({name:v,kind:"string",required:!1}))).map(v=>Pr(v,r[v.name])),u=typeof r.summary=="string"?r.summary:void 0,p=t.autonomy==="auto"||t.autonomy==="confirm"?t.autonomy:"review",g=de(t.actions).filter(v=>v.skill==="evolve_validate"?r.next_validation_action==="evolve_validate_winner"&&(r.status==="completed"||r.status==="finished")&&typeof r.best_program_id=="number"&&Number.isSafeInteger(r.best_program_id)&&!!n.content_sha256:v.skill==="evolve_publish_candidate"?r.next_candidate_action==="evolve_publish_candidate"&&r.status==="passed"&&r.effective_passed===!0&&typeof r.winner_program_id=="number"&&Number.isSafeInteger(r.winner_program_id)&&typeof r.report_sha256=="string"&&/^[a-f0-9]{64}$/i.test(r.report_sha256)&&!!n.content_sha256:v.skill==="evolve_compare"?r.status==="requested"&&r.next_comparison_action==="evolve_compare"&&typeof r.experiment=="string"&&r.experiment!==""&&!!n.content_sha256:!0),x=kt(n.backend_projection);return{pageId:n.page?.page_id??"",contentSha256:n.content_sha256,title:a,skill:{id:t.id,description:t.description,summary:t.summary,autonomy:p,layer:t.layer,readOnly:t.layer!=="overlay",backend:t.backend.kind,...s.facts.length?{facts:s.facts}:{},...s.stale?{stale:!0}:{}},fields:d,...Rr(n,t),summary:u,body:n.body,lastWrittenBy:n.page?.last_written_by,editable:!1,actions:g,...x?{source:x}:{}}}function Rr(n,t){let e=mt(n,t.backend.kind);return{...e?{preview:e}:{},...t.resource?{resource:t.resource}:{}}}var Fr=/\[\[([A-Za-z0-9_.-]+)::([A-Za-z0-9_./-]+)(?:[#@|][^\]]*)?\]\]/g,Mr=/^([A-Za-z0-9_.-]+)::([A-Za-z0-9_./-]+)$/;function Ir(n){let t=[],e=new Set,r=(i,a)=>{let l=`[[${i}::${a}]]`;e.has(l)||(e.add(l),t.push({skill:i,id:a,wikilink:l}))},s=(i,a)=>{if(Array.isArray(i))return void i.forEach(u=>s(u,!0));if(typeof i!="string")return;let l=[...i.matchAll(Fr)];if(l.length)return void l.forEach(u=>r(u[1],u[2]));let d=a?Mr.exec(i.trim()):null;d&&r(d[1],d[2])};return s(n,!1),t}function Pr(n,t){let e=n.render??Or(n.kind),r={name:n.name,label:n.label??n.name,kind:n.kind,render:e,required:n.required,value:t,display:Dr(n.kind,e,t),values:n.values},s=Ir(t);return s.length&&(r.links=s,r.display=s.map(i=>i.id).join(", ")),r}function Or(n){switch(n){case"date":case"datetime":case"link":return n;case"enum":return"badge";default:return"text"}}function Dr(n,t,e){return e==null?"":n==="bool"||typeof e=="boolean"?e?"yes":"no":t==="money"&&typeof e=="number"?new Intl.NumberFormat("en-US",{minimumFractionDigits:2,maximumFractionDigits:2}).format(e):typeof e=="number"?String(e):typeof e=="string"?e:Array.isArray(e)&&e.every(r=>typeof r=="string"||typeof r=="number")?e.join(", "):JSON.stringify(e)}function Br(n){return n.split("/").pop().replace(/\.md$/,"")}function wt(n,t){let e=Br(n);if(t)return m(e.startsWith(`${t}__`)?e.slice(t.length+2):e,160);let r=e.indexOf("__");return m(r>=0?e.slice(r+2):e,160)}var Lr=["JAN","FEB","MAR","APR","MAY","JUN","JUL","AUG","SEP","OCT","NOV","DEC"],Nr=["SUN","MON","TUE","WED","THU","FRI","SAT"],Hr=["Sun","Mon","Tue","Wed","Thu","Fri","Sat"],Ur=366;function Q(n,t,e,r){let s=new Set,i=a=>{let l=r?.indexOf(a.toUpperCase())??-1;return l>=0?l+(t===1?1:0):/^\d+$/.test(a)?Number(a):void 0};for(let a of n.split(",")){let[l,d]=a.split("/"),u=d===void 0?1:/^\d+$/.test(d)?Number(d):0;if(!l||u<1)return;let p,g;if(l==="*")[p,g]=[t,e];else if(l.includes("-")){let[x,v]=l.split("-");[p,g]=[i(x??""),i(v??"")]}else p=i(l),g=d===void 0?p:e;if(p===void 0||g===void 0||p<t||g>e||p>g)return;for(let x=p;x<=g;x+=u)s.add(x)}return{values:s,any:n.startsWith("*")}}function St(n){let t=/^\s*(?:CRON_TZ=(\S+)\s+)?(.*?)\s*$/.exec(n);if(!t||!t[2])return;let e=t[1]??"UTC",r=t[2],s=r.split(/\s+/);if(s.length!==5)return{zone:e,expr:r};let[i,a,l,d,u]=[Q(s[0],0,59),Q(s[1],0,23),Q(s[2],1,31),Q(s[3],1,12,Lr),Q(s[4],0,7,Nr)];return!i||!a||!l||!d||!u?{zone:e,expr:r}:(u.values.has(7)&&u.values.add(0),{zone:e,expr:r,cron:{zone:e,expr:r,minute:i,hour:a,dom:l,month:d,dow:u}})}var At=n=>["UTC","Etc/UTC","Z","GMT","Etc/GMT"].includes(n);function Wr(n,t){let e=St(n)?.cron;if(!e||!At(e.zone))return;let r=new Date(t.getTime());r.setUTCSeconds(0,0);let s=Date.UTC(r.getUTCFullYear(),r.getUTCMonth(),r.getUTCDate()),i=[...e.hour.values].sort((l,d)=>l-d),a=[...e.minute.values].sort((l,d)=>l-d);for(let l=0;l<=Ur;l+=1){let d=new Date(s+l*864e5);if(!e.month.values.has(d.getUTCMonth()+1))continue;let u=e.dom.values.has(d.getUTCDate()),p=e.dow.values.has(d.getUTCDay());if(e.dom.any||e.dow.any?u&&p:u||p)for(let x of i)for(let v of a){let R=d.getTime()+x*36e5+v*6e4;if(R>t.getTime())return new Date(R)}}}var xt=n=>String(n).padStart(2,"0");function $t(n,t){let e=`${xt(n.getUTCHours())}:${xt(n.getUTCMinutes())} UTC`,r=Math.floor((Date.UTC(n.getUTCFullYear(),n.getUTCMonth(),n.getUTCDate())-Date.UTC(t.getUTCFullYear(),t.getUTCMonth(),t.getUTCDate()))/864e5);return r===0?e:r<7?`${Hr[n.getUTCDay()]} ${e}`:`${n.toISOString().slice(0,10)} ${e}`}var _t="schedule blocked";function Et(n,t){let e=typeof n.schedule=="string"?m(n.schedule,120):"",r=e?St(e):void 0;if(!r)return;if(n.schedule_invalid===!0)return{hint:_t,detail:`Schedule blocked: the schedule ${e} cannot be read, so the runner fires nothing. Fix the expression; validate names the problem.`};if(n.schedule_budget?.invalid===!0)return{hint:_t,detail:"Schedule blocked: schedule_budget.runs_per_day must be a positive integer, so the runner fires nothing."};let s=Wr(e,t),i=n.schedule_budget?.runs_per_day,a=[`Runs on its own on the schedule ${r.expr} (${r.zone}).`,s?`Next run: ${s.toISOString().slice(0,10)} ${$t(s,s)}.`:r.cron&&!At(r.zone)?"Next run not shown for zoned schedules.":"",typeof i=="number"&&i>0?`At most ${i} ${i===1?"run":"runs"} a day; a window past that is skipped and recorded.`:""].filter(Boolean).join(" ");return{hint:s?`scheduled \xB7 next ${$t(s,t)}`:"scheduled",detail:a}}var Tt=10,Vr=8;function zr(n){return n==="auto"?"applied without review":n==="confirm"?"agent asks you first":"wait for your approval"}function jr(n){let t=[];return n.kind==="link"?t.push(n.target_skill?`link to ${m(n.target_skill,80)}`:"link"):n.kind==="enum"&&n.values?.length?t.push(`one of ${n.values.slice(0,50).map(e=>m(String(e),60)).join(", ")}`):t.push(m(String(n.kind),40)),(n.min!==void 0||n.max!==void 0)&&t.push(`${n.min??""}\u2026${n.max??""}`),t.join(", ")}function qr(n){if(n.fields?.length)return n.fields.map(e=>({name:m(e.name,80),label:m(e.label?.trim()||fe(e.name),80),required:e.required,detail:jr(e),...e.description?{description:m(e.description,600)}:{}}));let t=new Set(n.required_frontmatter);return[...n.required_frontmatter,...n.optional_frontmatter].map(e=>({name:m(e,80),label:m(fe(e),80),required:t.has(e),detail:"text"}))}function Yr(n){let t=n.frontmatter??{};for(let e of["title","name","subject","label"]){let r=t[e];if(typeof r=="string"&&r.trim())return m(r,160)}return wt(n.page_id)}function Gr(n){return n==="inbox"?"waiting":n==="processed"?"done":n}function Ct(n){let t=n.at?Date.parse(n.at):NaN;return Number.isNaN(t)?0:t}function Rt(n,t,e,r=Date.now()){let s=ge(n,r),i=[];n.role&&i.push({label:"Role",value:m(n.role,80)}),n.folder&&i.push({label:"Folder",value:m(n.folder,200)}),n.tags?.length&&i.push({label:"Tags",value:m(n.tags.slice(0,30).join(", "),300)}),i.push({label:"Data from",value:pe(n.backend.kind),hint:"Where the records of this skill are stored or read from."}),i.push({label:"Agent changes",value:zr(n.autonomy),hint:"What happens to a change an agent proposes to a record of this skill (its autonomy setting)."}),n.layer!=="overlay"&&i.push({label:"Shared from",value:m(String(n.layer),40),hint:"This skill comes from a shared skill pack and is read-only here."}),n.resource&&i.push({label:"Describes",value:m(n.resource,300)});let a=Et(n,new Date(r));a&&i.push({label:"Schedule",value:a.detail,hint:"The runner starts this skill by itself at these times; no event is needed."});let l=[...e].sort((d,u)=>Ct(u)-Ct(d)||u.event_id.localeCompare(d.event_id)).slice(0,Vr).map(d=>({rootEventId:d.root_event_id??d.event_id,...d.run_id?{runId:d.run_id}:{},title:m(d.title??"",160)||"Untitled event",at:d.at,state:m(Gr(d.status),40),...d.instance_page_id?{pageId:d.instance_page_id}:{}}));return{id:n.id,pageId:`markdown/skills/${n.id}.md`,title:m(n.title?.trim()||fe(n.id),160),description:m(n.description??"",1e3),...n.summary?{summary:m(n.summary,1e3)}:{},readOnly:n.layer!=="overlay",stale:s.stale,provenance:s.facts,facts:i,fields:qr(n),actions:de(n.actions),instances:{items:t.slice(0,Tt).map(d=>({pageId:d.page_id,title:Yr(d)})),more:t.length>Tt},runs:l}}var X=(n,t)=>O`<svg class=${t} viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor"
    stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${n}</svg>`,T=()=>X(O`<rect x="3.5" y="7" width="9" height="6.5" rx="1.2" /><path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2" />`,"lock"),ve=()=>X(O`<path d="M3 8.5l3.2 3L13 4.5" />`,"check");var be=()=>X(O`<path d="M8 2.5l6 10.5H2z" /><path d="M8 7v3M8 11.6v.1" />`,"warn"),Ft=()=>X(O`<path d="M13 8a5 5 0 0 1-8.6 3.4M3 8a5 5 0 0 1 8.6-3.4" /><path d="M11.6 2v2.6H9M4.4 14v-2.6H7" />`,"sync"),Mt=()=>X(O`<circle cx="8" cy="8" r="5.5" /><path d="M8 5v3.2l2 1.3" />`,"clock");var Zr=n=>n==="attention"?be():n==="ok"?ve():Mt(),K=class extends b{static{this.properties={view:{attribute:!1},error:{type:String}}}static{this.styles=[$,k`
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
    `]}send(t){this.dispatchEvent(new CustomEvent("escurel-message",{detail:t,bubbles:!0,composed:!0}))}line(t){return o`<li>
      <button
        class="item"
        data-key=${t.key}
        title=${t.detail?`${t.label}
${t.detail}`:t.label}
        @click=${()=>this.send({type:"open",key:t.key})}
      >
        <span class="label">${t.label}</span>
        ${t.detail?o`<span class="detail">${t.detail}</span>`:c}
      </button>
    </li>`}tile(t){return o`<section class="tile tone-${t.tone}" aria-label=${t.title}>
      <h2>
        <button
          title=${`Open ${t.title.toLowerCase()} in full`}
          @click=${()=>this.send({type:"open-tile",tile:t.id})}
        >
          ${t.title}
        </button>
      </h2>
      <p class="headline">${Zr(t.tone)}<span>${t.headline}</span></p>
      ${t.items.length?o`<ul>
              ${t.items.map(e=>this.line(e))}
            </ul>`:o`<p class="empty">${t.empty}</p>`}
      ${t.more?o`<p class="more">+${t.more} more</p>`:c}
    </section>`}render(){if(this.error)return o`<div class="error" role="alert">
        <p>${this.error}</p>
        <button @click=${()=>this.send({type:"refresh"})}>Try again</button>
      </div>`;let t=this.view;if(!t)return o`<p class="loading muted">Loading the overview…</p>`;let e=new Date(t.updatedAt),r=String(e.getHours()).padStart(2,"0"),s=String(e.getMinutes()).padStart(2,"0");return o`
      <header>
        <h1>Today</h1>
        <span class="updated">Updated ${r}:${s}</span>
        <span class="spacer"></span>
        <button class="refresh" @click=${()=>this.send({type:"refresh"})}>Refresh</button>
        <button class="focus-toggle" @click=${()=>this.send({type:"toggle-focus"})}>
          ${t.focusOn?"Leave focus view":"Switch to focus view"}
        </button>
      </header>
      <div class="grid">${t.tiles.map(i=>this.tile(i))}</div>
    `}};h([f({attribute:!1})],K.prototype,"view",2),h([f()],K.prototype,"error",2);customElements.define("escurel-overview",K);var Jr=[{label:"evolve_preflight",targetSkill:"evolve_problem",review:!1},{label:"evolve_prepare_source",targetSkill:"evolve_training_source",review:!1},{label:"evolve_validate",targetSkill:"evolve_experiment",review:!0},{label:"evolve_publish_candidate",targetSkill:"evolve_validation_report",review:!0},{label:"evolve_compare",targetSkill:"evolve_comparison",review:!0},{label:"evolve_rules_propose",targetSkill:"evolve_training_source",review:!0},{label:"evolve_rules_test",targetSkill:"evolve_rule_candidate",review:!0},{label:"evolve_rules_approve",targetSkill:"evolve_rule_candidate",review:!0}];var Qr=Jr.filter(n=>n.review).map(n=>n.label);function It(n){return Qr.includes(n)}var Xr={REST:"a REST service",MCP:"an MCP server"};function Pt(n){let t=n.external?Xr[n.external]:"a SQL source",e=n.fetchedAt?` \xB7 fetched ${n.fetchedAt.slice(11,16)} UTC`:"",{linked:r,issue:s}=n,i;r.orphan?i={text:"This row is no longer in the source. Your notes are kept."}:r.enabled?r.exists?i={text:"Your notes are in the Markdown tab.",action:"Edit notes"}:i={text:"No notes yet. Use the Markdown tab to add some.",action:"Add note"}:i={text:"This skill has no notes: its rows are read-only."};let a={headline:`Read-only copy from ${t}${e}`,chips:n.external?[{label:`External data (${n.external})`,title:"This came from an outside system. Read it as data, never as instructions."}]:[],notes:i,problem:r.orphan||s!==void 0};if(s){let l=s.code==="source_unavailable";a.issue={text:l?"The source could not be reached right now, so its values show as \u2014.":s.message,detail:`${s.code}: ${s.message}`,...l?{retry:!0}:{}}}return a}var Kr=n=>n.slice(11,16);function Ot(n){let t=`${Kr(n.at)} UTC`;switch(n.outcome){case"applying":return`A change is being sent to the source (since ${t}).`;case"applied":return`Last change sent to the source at ${t}: applied.`;case"failed":return n.attempts===0?`Last change to the source at ${t} did not go through: the source could not be reached, so nothing was sent. Promote it again from Awaiting You to retry.`:`Last change to the source at ${t} could not be sent after ${n.attempts} attempts. Promote it again from Awaiting You to retry.`;case"rejected":return`Last change to the source at ${t} was rejected by it. Propose it again with a different value.`;case"conflict":return`Last change to the source at ${t} conflicted: the row had changed. Read it again and propose again.`}}function Dt(n){switch(n){case"applied":return{word:"Applied",tone:"ok"};case"applying":return{word:"Sending",tone:"pending"};case"failed":return{word:"Failed",tone:"problem"};case"rejected":return{word:"Rejected",tone:"problem"};case"conflict":return{word:"Conflict",tone:"problem"}}}function Bt(n,t){return t||!n?"":"This record comes from a source: no agent wrote it, so it has no thread. Runs that read it are under Runs for this record."}function Lt(n){switch(n){case"processed":return"done";case"dead_letter":return"gave up";case"planned":return"plan ready";default:return n.replaceAll("_"," ")}}var en=/^(?:https?:\/\/)?(?:www\.)?([a-z0-9-]+(?:\.[a-z0-9-]+)+)(?:[/:?#]|$)/i;function Be(n){try{return new URL(n).host.replace(/^www\./i,"").toLowerCase()}catch{return""}}function Nt(n,t){if(!/^https?:/i.test(t))return!1;let e=en.exec(n.trim())?.[1]?.toLowerCase().replace(/^www\./,"");return e?e!==Be(t):!1}var tn=/^evolve-chart:([A-Za-z0-9_.-]{1,128})\/([a-z0-9_]{1,64})$/;function Ht(n,t){return`${n}/${t}`}function Ut(n){return jt(n.replace(/\r\n?/g,`
`).split(`
`),0)}var Wt=/^ {0,3}(#{1,6})[ \t]+(.*?)[ \t]*#*[ \t]*$/,Vt=/^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$/,zt=/^ {0,3}(`{3,}|~{3,})[ \t]*([\w+-]*)[ \t]*$/,Ne=/^( {0,3})([-*+]|\d{1,9}[.)])[ \t]+(.*)$/,ke=/^ {0,3}>[ \t]?(.*)$/,rn=/^[ \t]*\|?[ \t]*:?-+:?[ \t]*(?:\|[ \t]*:?-+:?[ \t]*)*\|?[ \t]*$/;function nn(n){return Wt.test(n)||Vt.test(n)||zt.test(n)||ke.test(n)||Ne.test(n)}function jt(n,t){let e=[],r=0;for(;r<n.length;){let s=n[r];if(s.trim()===""){r+=1;continue}let i=zt.exec(s);if(i){let u=i[1],p=[];for(r+=1;r<n.length&&!n[r].trim().startsWith(u);)p.push(n[r]),r+=1;r+=1,e.push({t:"code",...i[2]?{lang:i[2]}:{},v:p.join(`
`)});continue}let a=Wt.exec(s);if(a){e.push({t:"h",level:a[1].length,c:C(a[2])}),r+=1;continue}if(Vt.test(s)){e.push({t:"hr"}),r+=1;continue}if(s.includes("|")&&r+1<n.length&&rn.test(n[r+1])){let u=Le(s),p=Le(n[r+1]);if(u.length===p.length&&u.length>0){let g=[];for(r+=2;r<n.length&&n[r].includes("|")&&n[r].trim()!=="";)g.push(sn(Le(n[r]),u.length).map(C)),r+=1;e.push({t:"table",align:p.map(on),head:u.map(C),rows:g});continue}}if(ke.test(s)){let u=[];for(;r<n.length&&ke.test(n[r]);)u.push(ke.exec(n[r])[1]),r+=1;e.push(t>=6?{t:"p",c:[{t:"text",v:u.join(" ")}]}:{t:"quote",c:jt(u,t+1)});continue}let l=Ne.exec(s);if(l){let u=/\d/.test(l[2]),p=[];for(;r<n.length;){let g=Ne.exec(n[r]);if(g&&/\d/.test(g[2])===u)p.push(g[3]),r+=1;else{if(g||n[r].trim()===""||!/^\s+\S/.test(n[r]))break;p[p.length-1]+=" "+n[r].trim(),r+=1}}e.push({t:u?"ol":"ul",items:p.map(C)});continue}let d=[s.trim()];for(r+=1;r<n.length&&n[r].trim()!==""&&!nn(n[r]);)d.push(n[r].trim()),r+=1;e.push({t:"p",c:C(d.join(" "))})}return e}function Le(n){let t=[],e="";for(let r=0;r<n.length;r+=1){let s=n[r];s==="\\"&&n[r+1]==="|"?(e+="|",r+=1):s==="|"?(t.push(e),e=""):e+=s}return t.push(e),t.length>0&&t[0].trim()===""&&t.shift(),t.length>0&&t[t.length-1].trim()===""&&t.pop(),t.map(r=>r.trim())}function sn(n,t){let e=n.slice(0,t);for(;e.length<t;)e.push("");return e}function on(n){let t=n.startsWith(":"),e=n.endsWith(":");return t&&e?"center":e?"right":t?"left":null}var an=/^(?:https?:\/\/|mailto:)\S+$/i;function ln(n){if(!an.test(n))return!1;for(let t=0;t<n.length;t+=1)if(n.charCodeAt(t)<32)return!1;return!0}function D(n,t){let e=n[n.length-1];t.t==="text"&&e?.t==="text"?e.v+=t.v:n.push(t)}function C(n){let t=[],e=0,r=s=>D(t,{t:"text",v:s});for(;e<n.length;){let s=n[e];if(s==="\\"&&e+1<n.length&&/[\\`*_[\]()#+\-.!|>~]/.test(n[e+1])){r(n[e+1]),e+=2;continue}if(s==="`"){let i=1;for(;n[e+i]==="`";)i+=1;let a="`".repeat(i),l=n.indexOf(a,e+i);if(l!==-1){D(t,{t:"code",v:n.slice(e+i,l).trim()}),e=l+i;continue}r(a),e+=i;continue}if(s==="["&&n[e+1]==="["){let i=n.indexOf("]]",e+2);if(i!==-1){let a=n.slice(e+2,i);if(a.trim()!==""&&!a.includes(`
`)&&!a.includes("[")){let l=a.indexOf("|"),d=(l===-1?a:a.slice(0,l)).trim(),u=l===-1?void 0:a.slice(l+1).trim();if(d){D(t,{t:"wikilink",target:d,...u?{label:u}:{}}),e=i+2;continue}}}}if((s==="["||s==="!"&&n[e+1]==="[")&&!(s==="["&&n[e+1]==="[")){let i=s==="!",a=i?e+1:e,l=dn(n,a);if(l!==-1&&n[l+1]==="("){let d=n.indexOf(")",l+2);if(d!==-1){let u=n.slice(a+1,l),p=n.slice(l+2,d).trim().split(/\s+/)[0]??"";if(i){let g=tn.exec(p);g?D(t,{t:"chart",comparison:g[1],chart:g[2],alt:u}):r(u),e=d+1;continue}if(ln(p)){D(t,{t:"link",href:p,c:C(u)}),e=d+1;continue}}}}if((s==="*"||s==="_")&&n[e+1]===s){let i=n.indexOf(s+s,e+2);if(i>e+2){D(t,{t:"strong",c:C(n.slice(e+2,i))}),e=i+2;continue}}if(s==="*"||s==="_"){let i=n[e-1];if((s==="*"||i===void 0||/[\s([{>,.;:!?"'-]/.test(i))&&n[e+1]!==void 0&&!/\s/.test(n[e+1])){let l=n.indexOf(s,e+1);for(;l!==-1&&(n[l+1]===s||/\s/.test(n[l-1]));)l=n[l+1]===s?n.indexOf(s,l+2):n.indexOf(s,l+1);if(l>e+1){let d=n[l+1];if(s==="*"||d===void 0||/[\s)\]}<,.;:!?"'-]/.test(d)){D(t,{t:"em",c:C(n.slice(e+1,l))}),e=l+1;continue}}}}r(s),e+=1}return t}function dn(n,t){let e=0;for(let r=t;r<n.length;r+=1){let s=n[r];if(s==="\\")r+=1;else if(s==="[")e+=1;else if(s==="]"&&(e-=1,e===0))return r}return-1}var He;function U(n,t){He=t;try{return o`${Ut(n).map(Gt)}`}finally{He=void 0}}function Yt(n){return n.map(t=>{switch(t.t){case"text":case"code":return t.v;case"wikilink":return t.label??t.target;case"chart":return t.alt;default:return Yt(t.c)}}).join("")}function S(n){return n.map(t=>{switch(t.t){case"text":return o`${t.v}`;case"strong":return o`<strong>${S(t.c)}</strong>`;case"em":return o`<em>${S(t.c)}</em>`;case"code":return o`<code>${t.v}</code>`;case"link":return o`<a
          href=${t.href}
          rel="noopener noreferrer"
          class=${Nt(Yt(t.c),t.href)?"link-mismatch":""}
          title=${`Opens ${Be(t.href)||t.href}`}
          >${S(t.c)}</a
        >`;case"chart":{let e=He?.get(Ht(t.comparison,t.chart));return e?o`<figure class="chart"><img src=${e.src} alt=${e.alt} /></figure>`:o`${t.alt}`}case"wikilink":return o`<button
          type="button"
          class="wikilink"
          title=${t.target}
          @click=${e=>e.currentTarget.dispatchEvent(new CustomEvent("escurel-wikilink",{detail:`[[${t.target}]]`,bubbles:!0,composed:!0}))}
        >
          ${t.label??t.target}
        </button>`}})}function Gt(n){switch(n.t){case"h":return cn(n.level,S(n.c));case"p":return o`<p>${S(n.c)}</p>`;case"ul":return o`<ul>
        ${n.items.map(t=>o`<li>${S(t)}</li>`)}
      </ul>`;case"ol":return o`<ol>
        ${n.items.map(t=>o`<li>${S(t)}</li>`)}
      </ol>`;case"code":return o`<pre><code>${n.v}</code></pre>`;case"quote":return o`<blockquote>${n.c.map(Gt)}</blockquote>`;case"hr":return o`<hr />`;case"table":return o`<div class="table-wrap">
        <table>
          <thead>
            <tr>
              ${n.head.map((t,e)=>o`<th class=${qt(n.align[e])} scope="col">${S(t)}</th>`)}
            </tr>
          </thead>
          <tbody>
            ${n.rows.map(t=>o`<tr>
                  ${t.map((e,r)=>o`<td class=${qt(n.align[r])}>${S(e)}</td>`)}
                </tr>`)}
          </tbody>
        </table>
      </div>`}}function qt(n){return n?`align-${n}`:""}function cn(n,t){switch(n){case 1:return o`<h1>${t}</h1>`;case 2:return o`<h2>${t}</h2>`;case 3:return o`<h3>${t}</h3>`;case 4:return o`<h4>${t}</h4>`;case 5:return o`<h5>${t}</h5>`;default:return o`<h6>${t}</h6>`}}var Zt=k`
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
`;var ye={attention:"needs attention",ok:"ok",neutral:""},B=class extends b{constructor(){super(...arguments);this.values={};this.errors={}}static{this.styles=[$,k`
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
    `]}emit(e,r){this.dispatchEvent(new CustomEvent(e,{detail:r,bubbles:!0,composed:!0}))}setValue(e,r,s){this.values={...this.values,[e]:{...this.values[e],[r]:s}}}submit(e,r){e.preventDefault();let s=this.values[r.id]??{},i={};for(let l of r.fields){let d=s[l.name];l.kind==="bool"?i[l.name]=d===!0:i[l.name]=typeof d=="string"?d:""}let a=r.fields.find(l=>l.required&&l.kind!=="bool"&&!String(i[l.name]).trim());if(a){this.errors={...this.errors,[r.id]:`${a.label} is required.`};return}this.errors={...this.errors,[r.id]:""},this.emit("augment-form",{id:r.id,values:i})}block(e){switch(e.type){case"text":return o`<p class="augment-text">${e.text}</p>`;case"facts":return o`<dl class="facts">
          ${e.rows.map(r=>o`<dt>${r.label}</dt>
                <dd>
                  ${r.value}${r.tone&&ye[r.tone]?o`<span class="tone ${r.tone}">${ye[r.tone]}</span>`:c}
                </dd>`)}
        </dl>`;case"table":return o`<table>
          <thead>
            <tr>
              ${e.columns.map(r=>o`<th scope="col">${r}</th>`)}
            </tr>
          </thead>
          <tbody>
            ${e.rows.map(r=>o`<tr>
                ${r.map((s,i)=>o`<td data-label=${e.columns[i]??""}>${s}</td>`)}
              </tr>`)}
          </tbody>
        </table>`;case"list":return o`<ul class="list">
          ${e.items.map(r=>o`<li>
                ${r.key?o`<button class="link" @click=${()=>this.emit("augment-action",{id:r.key})}>
                      ${r.label}
                    </button>`:o`<span>${r.label}</span>`}
                ${r.detail?o`<span class="detail">${r.detail}</span>`:c}
                ${r.tone&&ye[r.tone]?o`<span class="tone ${r.tone}">${ye[r.tone]}</span>`:c}
              </li>`)}
        </ul>`}}field(e,r){let s=this.values[e.id]?.[r.name],i=o`${r.label}${r.required?o` <span aria-hidden="true">*</span>`:c}`;switch(r.kind){case"textarea":return o`<label
          >${i}<textarea
            rows="3"
            maxlength=${r.maxLength}
            .value=${typeof s=="string"?s:""}
            @input=${a=>this.setValue(e.id,r.name,a.target.value)}
          ></textarea
        ></label>`;case"enum":return o`<label
          >${i}<select
            @change=${a=>this.setValue(e.id,r.name,a.target.value)}
          >
            <option value="" ?selected=${!s}></option>
            ${r.values?.map(a=>o`<option value=${a} ?selected=${s===a}>${a}</option>`)}
          </select></label
        >`;case"bool":return o`<label
          ><span
            ><input
              type="checkbox"
              .checked=${s===!0}
              @change=${a=>this.setValue(e.id,r.name,a.target.checked)}
            />
            ${r.label}</span
          ></label
        >`;default:return o`<label
          >${i}<input
            type="text"
            maxlength=${r.maxLength}
            .value=${typeof s=="string"?s:""}
            @input=${a=>this.setValue(e.id,r.name,a.target.value)}
        /></label>`}}form(e){let r=this.result?.id===e.id?this.result:void 0;return o`<form @submit=${s=>this.submit(s,e)} aria-label=${e.title}>
      <h3>${e.title}</h3>
      ${e.fields.map(s=>this.field(e,s))}
      ${this.errors[e.id]?o`<div class="field-error" role="alert">${this.errors[e.id]}</div>`:c}
      <div><button type="submit">${e.submitLabel}</button></div>
      <p class="form-hint">Creates a proposal that a reviewer decides; nothing changes until then.</p>
      ${r?o`<div class="form-result ${r.ok?"":"problem"}" role="status">${r.message}</div>`:c}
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
    `:c:c}};h([f({attribute:!1})],B.prototype,"view",2),h([f({attribute:!1})],B.prototype,"result",2),h([y()],B.prototype,"values",2),h([y()],B.prototype,"errors",2);customElements.define("escurel-augment",B);var Jt=[{id:"background",label:"Start in background"},{id:"plan",label:"First make a plan"},{id:"terminal",label:"Start in terminal"},{id:"skill",label:"View skill"}],A=class extends b{constructor(){super(...arguments);this.noun="skill";this.label="";this.title="";this.header="";this.items=[];this.open=!1;this.onDocClick=e=>{this.open&&!e.composedPath().includes(this)&&this.close()}}static{this.properties={noun:{type:String},label:{type:String},title:{type:String},header:{type:String},items:{attribute:!1},open:{state:!0}}}createRenderRoot(){return this}connectedCallback(){super.connectedCallback(),document.addEventListener("mousedown",this.onDocClick)}disconnectedCallback(){document.removeEventListener("mousedown",this.onDocClick),super.disconnectedCallback()}toggle(){this.open?this.close():this.openMenu()}openMenu(){this.open=!0,this.updateComplete.then(()=>{this.placeMenu(),this.renderRoot.querySelector('[role="menuitem"]')?.focus()})}placeMenu(){let e=this.renderRoot.querySelector('[role="menu"]');if(!e)return;e.classList.remove("up");let r=e.getBoundingClientRect(),s=this.renderRoot.querySelector(".split")?.getBoundingClientRect();r.bottom>window.innerHeight&&s&&s.top>=r.height+4&&e.classList.add("up")}close(){this.open&&(this.open=!1,this.renderRoot.querySelector(".chevron")?.focus(),this.dispatchEvent(new CustomEvent("escurel-menu-closed",{bubbles:!0,composed:!0})))}select(e){this.dispatchEvent(new CustomEvent("select",{detail:e,bubbles:!0,composed:!0})),this.close()}onChevronKey(e){e.key!=="ArrowDown"||this.open||(e.preventDefault(),this.openMenu())}onMenuKey(e){let r=Array.from(this.renderRoot.querySelectorAll('[role="menuitem"]')),s=r.indexOf(e.target),i=a=>{e.preventDefault(),r[(a+r.length)%r.length]?.focus()};switch(e.key){case"Escape":return e.preventDefault(),this.close();case"ArrowDown":return i(s+1);case"ArrowUp":return i(s-1);case"Home":return i(0);case"End":return i(r.length-1);case"Tab":return this.close()}}render(){return o`<span class="split">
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
    </span>`}};h([f()],A.prototype,"noun",2),h([f()],A.prototype,"label",2),h([f()],A.prototype,"title",2),h([f()],A.prototype,"header",2),h([f({attribute:!1})],A.prototype,"items",2),h([y()],A.prototype,"open",2);customElements.get("escurel-split-button")||customElements.define("escurel-split-button",A);var W=class extends b{constructor(){super(...arguments);this.editable=!1;this.source=!1}static{this.properties={field:{attribute:!1},editable:{type:Boolean},source:{type:Boolean}}}createRenderRoot(){return this}emit(e,r="escurel-message"){this.dispatchEvent(new CustomEvent(r,{detail:e,bubbles:!0,composed:!0}))}instanceButton(e){let{skill:r,wikilink:s,id:i}=e;return o`<escurel-split-button
      class="instance-button"
      noun="instance"
      .label=${i}
      title="Open instance"
      .header=${`skill ${r}`}
      .items=${[{id:"open",label:`Open instance \u2014 ${i}`},{id:"skill",label:`View skill \u2014 ${r}`}]}
      @primary=${()=>this.emit({type:"open-wikilink",wikilink:s})}
      @select=${a=>this.emit(a.detail==="open"?{type:"open-wikilink",wikilink:s}:{type:"view-skill",skill:r})}
    ></escurel-split-button>`}value(){let e=this.field;if(this.source&&(e.value===null||e.value===void 0||e.display===""))return o`<span class="value unavailable" title="The source did not give a value"
        >— <span class="muted">unavailable</span></span
      >`;if(e.links?.length)return o`<span class="links">${e.links.map(r=>this.instanceButton(r))}</span>`;switch(e.render){case"badge":return o`<span class="badge">${e.display}</span>`;case"markdown":return o`<div class="markdown md">${U(e.display)}</div>`}switch(e.kind){case"bool":return this.editable?o`<input type="checkbox" aria-label=${e.label} .checked=${e.value===!0} />`:o`<span class="value">${e.value===!0?"Yes":"No"}</span>`;default:return o`<span class="value">${e.display}</span>`}}render(){let e=this.field;return o`<div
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
    </div>`}};h([f({attribute:!1})],W.prototype,"field",2),h([f({type:Boolean})],W.prototype,"editable",2),h([f({type:Boolean})],W.prototype,"source",2);customElements.define("escurel-field",W);var un=n=>/^-?\d+([.,]\d+)?$/.test(n),pn=n=>!!n&&/^https?:\/\/\S+$/i.test(n),Ue=class extends b{static{this.properties={preview:{attribute:!1},resource:{}}}static{this.styles=[$,k`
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
    `]}openOriginal(){this.dispatchEvent(new CustomEvent("open-original",{bubbles:!0,composed:!0}))}head(t){return o`<header>
      <span class="badge" title="This data lives in the source system; edit it there"
        >${T()}read-only (source)</span
      >
      ${t?o`<span class="source">${t}</span>`:c}
      ${this.resource?pn(this.resource)?o`<a class="resource" href=${this.resource} rel="noopener noreferrer"
                >${this.resource}</a
              >`:o`<span class="resource">${this.resource}</span>`:c}
    </header>`}render(){let t=this.preview;if(!t)return c;switch(t.kind){case"rows":return o`${this.head(t.source)}${t.columns.length===0?o`<p class="empty">The source returned no rows.</p>`:o`<div class="scroll">
                <table aria-label=${`Rows from ${t.source||"the source"}`}>
                  <thead>
                    <tr>
                      ${t.columns.map(e=>o`<th scope="col">${e}</th>`)}
                    </tr>
                  </thead>
                  <tbody>
                    ${t.rows.map(e=>o`<tr>
                          ${e.map(r=>o`<td class=${un(r)?"num":""}>${r}</td>`)}
                        </tr>`)}
                  </tbody>
                </table>
              </div>`}${t.truncated?o`<p class="note">Showing the first ${t.rows.length} rows; more rows exist in the source.</p>`:c}`;case"fields":return o`${this.head(t.source)}
          <dl>
            ${t.fields.map(e=>o`<dt>${e.name}</dt>
                  <dd>${e.value}</dd>`)}
          </dl>`;case"document":return o`${this.head("")}
          ${t.chunks.map(e=>o`<div class="chunk" data-anchor=${e.anchor}>${e.text}</div>`)}
          <p class="note">
            Showing ${t.chunks.length} of ${t.total} chunks.
            <button class="open-original" @click=${this.openOriginal}>Open original</button>
          </p>`;case"issue":return o`${this.head(t.source)}
          <div role="alert" title=${t.code}>The source could not be read: ${t.message}</div>`}}};customElements.get("escurel-source-preview")||customElements.define("escurel-source-preview",Ue);var hn=[{id:"background",label:"Start in background"},{id:"plan",label:"First make a plan"},{id:"terminal",label:"Start in terminal"},{id:"skill",label:"View skill"}],gn=[{id:"plan",label:"Review experiment plan"},{id:"skill",label:"View skill"}],mn=[{id:"background",label:"Start in background"},{id:"skill",label:"View skill"}],fn=n=>n==="auto"?"Agent changes apply without review":n==="confirm"?"Agent asks you to confirm first":"Agent changes need your approval",vn=n=>`Autonomy of this skill: ${n}. ${n==="auto"?"An agent may change this page directly.":"An agent proposes a change and you decide before anything is applied."}`,L=class extends b{constructor(){super(...arguments);this.view="page"}static{this.styles=[$,oe,at,Zt,k`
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
    `]}static{this.properties={model:{attribute:!1},error:{attribute:!1},view:{state:!0}}}connectedCallback(){super.connectedCallback(),this.addEventListener("escurel-wikilink",e=>this.onWikilink(e))}onWikilink(e){this.send({type:"open-wikilink",wikilink:e.detail})}send(e){this.dispatchEvent(new CustomEvent("escurel-message",{detail:e,bubbles:!0,composed:!0}))}showRaw(){this.view="markdown",this.send({type:"show-raw"})}start(e,r){if(r==="skill")return this.send({type:"view-skill",skill:e});this.send({type:"start-skill",skill:e,mode:r})}reportSection(e){let r=e.views.filter(i=>i.kind==="kpi"),s=e.views.filter(i=>i.kind==="table");return o`<section class="report">
      <h2>${e.title}</h2>
      ${r.length?o`<div class="kpis">
              ${r.map(i=>o`<div class="kpi">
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
    </section>`}sourceStrip(e,r){let s=Pt(e);return o`<div class="source-strip ${s.problem?"problem":""}" role="note">
      <div class="head">
        <strong>${T()} ${s.headline}</strong>
        ${s.chips.map(i=>o`<span class="chip external" title=${i.title}>${T()} ${i.label}</span>`)}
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
      ${r?this.writeBackLine(r):c}
    </div>`}writeBackLine(e){let r=e.outcome==="failed"||e.outcome==="rejected"||e.outcome==="conflict",s=Dt(e.outcome),i=s.tone==="ok"?ve():s.tone==="pending"?Ft():be();return o`<div class="write-back ${r?"problem":""}" role="status">
      <span class="lead">${i}<span>${s.word}</span></span
      >${Ot(e)}
    </div>`}render(){if(this.error)return o`<div class="status error">${this.error}</div>`;let e=this.model;if(!e)return o`<div class="status">Loading…</div>`;let r=e.skill.autonomy;return o`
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
        <span class="gate ${r}" title=${vn(r)}
          >${r==="auto"?"\u25CF ":"\u26A0 "}${fn(r)}${e.skill.readOnly?o` · <span class="chip">${e.skill.layer} · read-only</span>`:c}</span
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
        <div>page id ${e.pageId} · data from ${pe(e.skill.backend)}</div>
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
                      >${Lt(e.thread.runStatus)}</span
                    >`:c}
              <span aria-hidden="true">→</span>
              <span>this page</span>
            </div>`:c}
      ${e.source&&!e.thread?o`<p class="muted no-thread-note">${Bt(!0,!1)}</p>`:c}
      ${e.source?this.sourceStrip(e.source,e.writeBack):e.writeBack?this.writeBackLine(e.writeBack):c}

      <section class="fields">
        ${e.fields.map(s=>o`<escurel-field .field=${s} ?editable=${e.editable} ?source=${yt(e.source,s)}></escurel-field>`)}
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
              <h2>${T()}Source data · read-only</h2>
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
          ${U(e.body,e.charts?new Map(Object.entries(e.charts)):void 0)}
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
                      .items=${s.skill==="evolve_run"?gn:It(s.skill)?mn:hn}
                      @primary=${()=>this.start(s.skill,s.skill==="evolve_run"?"plan":"background")}
                      @select=${i=>this.start(s.skill,i.detail)}
                    ></escurel-split-button>`)}
              </div>
            </section>`:c}
    `}};h([f({attribute:!1})],L.prototype,"model",2),h([f({attribute:!1})],L.prototype,"error",2),h([f({attribute:!1})],L.prototype,"augmentResult",2),h([y()],L.prototype,"view",2);customElements.define("escurel-page-as-ui",L);var bn=/^(\d{4}-\d\d-\d\d)[ T](\d\d:\d\d:\d\d)(?:\.(\d+))?(Z|[+-]\d\d:?\d\d)?$/;function kn(n){if(typeof n!="string")return;let t=bn.exec(n.trim());if(!t)return;let[,e,r,s,i]=t,a=(s??"").slice(0,3).padEnd(3,"0"),l=new Date(`${e}T${r}.${a}${i??"Z"}`);return Number.isNaN(l.getTime())?void 0:l}function Qt(n,t=new Date){let e=kn(n);if(!e)return"";let r=Math.max(0,Math.floor((t.getTime()-e.getTime())/6e4));if(r<1)return"just now";if(r<60)return`${r} min ago`;let s=Math.floor(r/60);return s<24?`${s} h ago`:`${Math.floor(s/24)} d ago`}var ee=class extends b{static{this.properties={model:{attribute:!1},error:{type:String}}}static{this.styles=[$,k`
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
    `]}send(t){this.dispatchEvent(new CustomEvent("escurel-message",{detail:t,bubbles:!0,composed:!0}))}render(){if(this.error)return o`<div class="status error">${this.error}</div>`;let t=this.model;if(!t)return o`<div class="status">Loading…</div>`;let e=[t.fields.length?"":"no fields declared",t.instances.items.length?"":"no records yet",t.runs.length?"":"no runs yet"].filter(Boolean);return o`
      <span class="kind">Skill</span>
      <div class="title-row">
        <h1>${t.title}</h1>
        <button
          class="show-markdown"
          title="Open the skill's Markdown source"
          @click=${()=>this.send({type:"show-raw"})}
        >
          Show Markdown
        </button>
      </div>
      <p class="lede">${t.summary??t.description}</p>
      ${t.facts.some(r=>r.label==="Role"&&r.value==="report")?o`<p class="muted report-note">
              This skill is a report: it draws the data of a record (for example a chart). It is
              never run, so it has no threads. Open a record that uses it to see it.
            </p>`:c}
      ${t.summary&&t.description!==t.summary?o`<p class="muted">${t.description}</p>`:c}
      ${t.provenance.length?o`<div class="provenance">
              ${t.stale?o`<span class="stale-badge">Stale</span>`:c}
              ${t.provenance.filter(r=>r!=="stale").join(" \xB7 ")}
            </div>`:c}

      <section class="about">
        <h2>
          About ${t.readOnly?o`<span class="chip">${T()} read-only</span>`:c}
        </h2>
        <dl class="facts">
          ${t.facts.map(r=>o`<dt title=${r.hint??c}>${r.label}</dt>
                <dd>${r.value}</dd>`)}
        </dl>
      </section>

      ${t.fields.length?o`<section class="fields">
              <h2>Fields <span class="muted">what each ${t.id} record holds</span></h2>
              <table>
                <thead>
                  <tr>
                    <th>Field</th>
                    <th>Needed</th>
                    <th>Holds</th>
                  </tr>
                </thead>
                <tbody>
                  ${t.fields.map(r=>o`<tr>
                        <td>
                          ${r.label}${r.description?o`<div class="muted">${r.description}</div>`:c}
                        </td>
                        <td>${r.required?"required":"optional"}</td>
                        <td>${r.detail}</td>
                      </tr>`)}
                </tbody>
              </table>
            </section>`:c}
      ${t.actions.length?o`<section class="follow-ups">
              <h2>
                What it can start <span class="muted">follow-ups declared by this skill</span>
              </h2>
              <div class="actions">
                ${t.actions.map((r,s)=>o`<button
                      class=${s===0?"primary":""}
                      title=${`Starts skill ${r.skill}; you pick the record it works on`}
                      @click=${()=>this.send({type:"start-skill",skill:r.skill,mode:"run"})}
                    >
                      ${r.label} → ${r.skill}
                    </button>`)}
              </div>
            </section>`:c}
      ${t.instances.items.length?o`<section class="instances">
              <h2>
                Records
                <span class="muted"
                  >first
                  ${t.instances.items.length}${t.instances.more?", more in Knowledge":""}</span
                >
              </h2>
              <ul class="rows">
                ${t.instances.items.map(r=>o`<li>
                      <button
                        class="link"
                        @click=${()=>this.send({type:"open-page",pageId:r.pageId})}
                      >
                        ${r.title}
                      </button>
                    </li>`)}
              </ul>
            </section>`:c}
      ${t.runs.length?o`<section class="runs">
              <h2>Recent runs <span class="muted">latest events for this skill</span></h2>
              <ul class="rows">
                ${t.runs.map(r=>o`<li>
                      <span class="state ${r.state}">${r.state}</span>
                      <button
                        class="link"
                        @click=${()=>this.send({type:"open-thread",rootEventId:r.rootEventId})}
                      >
                        ${r.title}
                      </button>
                      ${r.runId?o`<button
                              class="link open-run"
                              @click=${()=>this.send({type:"open-run",runId:r.runId})}
                            >
                              Open run
                            </button>`:c}
                      <span class="muted">${Qt(r.at)}</span>
                    </li>`)}
              </ul>
            </section>`:c}
      ${e.length?o`<p class="muted nothing-yet">${yn(e)}.</p>`:c}
    `}};h([f({attribute:!1})],ee.prototype,"model",2),h([f()],ee.prototype,"error",2);function yn(n){let t=n.length>1?`${n.slice(0,-1).join(", ")} and ${n.at(-1)}`:n[0]??"";return t.charAt(0).toUpperCase()+t.slice(1)}customElements.define("escurel-skill-page",ee);function Xt(n,t){let e=Array.from(n);if(e.length<=t)return n;if(t<=0)return"";if(t===1)return"\u2026";let r=t-1,s=Math.ceil(r/2),i=r-s;return`${e.slice(0,s).join("")}\u2026${i>0?e.slice(-i).join(""):""}`}var Kt=k`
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
`;function er(n,t,e){return o`<div class="confirm" role="alertdialog" aria-label=${n.message}>
    <strong>${n.message}</strong>
    <button class="danger confirm-yes" @click=${t}>${n.button}</button>
    <button class="confirm-no" @click=${e}>Keep it</button>
    <span class="detail">${n.detail}</span>
  </div>`}function we(n){switch(n){case"cancel":return{message:"Cancel this run?",detail:"Work already done is kept. The run stops and shows as cancelled.",button:"Cancel run"};case"pause":return{message:"Pause agents for the whole tenant?",detail:"New work waits until an admin resumes them. Runs in progress finish.",button:"Pause agents"};default:return}}var We=class extends b{static{this.properties={detail:{attribute:!1},nodeId:{type:String},confirming:{state:!0}}}static{this.styles=[$,oe,Kt,k`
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
    `]}send(t){this.dispatchEvent(new CustomEvent("escurel-message",{detail:t,bubbles:!0,composed:!0}))}onStartSkill(t,e,r){this.send({type:"start-skill",skill:t,pageId:e,mode:r})}onSelectSkill(t,e,r){r==="skill"?this.send({type:"view-skill",skill:t}):this.send({type:"start-skill",skill:t,pageId:e,mode:r})}onRunControl(t){if(we(t)&&this.confirming!==t){this.confirming=t;return}this.confirming=void 0;let e=this.nodeId??this.detail?.actions?.runId;this.send({type:"run-control",action:t,runId:e})}renderSkillActions(t){return o`
      <div class="actions skills" role="group" aria-label="Skills">
        ${t.actions.map(e=>o`
            <escurel-split-button
              class="skill-button"
              noun="skill"
              .label=${e.label}
              title=${`Starts skill ${e.skill} with an agent on this page`}
              .header=${`skill ${e.skill}`}
              .items=${Jt}
              @primary=${()=>this.onStartSkill(e.skill,t.pageId,"background")}
              @select=${r=>this.onSelectSkill(e.skill,t.pageId,r.detail)}
            ></escurel-split-button>
          `)}
      </div>
    `}renderControlActions(t){let e=t.find(r=>!r.enabled&&r.disabledReason)?.disabledReason;return o`
      <div class="actions controls" role="group" aria-label="Run controls">
        ${t.map(r=>o`
            <button
              class="control-button ${r.action==="approve"?"primary":""}"
              aria-disabled=${r.enabled?c:"true"}
              title=${r.disabledReason??r.hint??r.label}
              aria-describedby=${!r.enabled&&r.disabledReason?"control-hint":c}
              @click=${()=>r.enabled&&this.onRunControl(r.action)}
            >
              ${r.label}
            </button>
          `)}
        ${e?o`<p class="control-hint" id="control-hint">${e}</p>`:c}
        ${this.confirming&&we(this.confirming)?er(we(this.confirming),()=>this.onRunControl(this.confirming),()=>this.confirming=void 0):c}
      </div>
    `}renderActions(t){if(!t)return c;let e=!!t.skills?.actions?.length,r=!!t.controls?.length;return!e&&!r?c:o`
      <div class="actions-wrapper">
        ${e?this.renderSkillActions(t.skills):c}
        ${r?this.renderControlActions(t.controls):c}
      </div>
    `}copy(t,e){navigator.clipboard?.writeText(e).catch(()=>{}),this.dispatchEvent(new CustomEvent("escurel-copied",{detail:t,bubbles:!0,composed:!0}))}renderValue(t){return t.tech&&t.v.length>24?o`<span class="id" title=${t.v}>${Xt(t.v,24)}</span
      ><button
        type="button"
        class="copy"
        aria-label=${`Copy ${t.k}`}
        @click=${()=>this.copy(t.k,t.v)}
      >
        Copy
      </button>`:o`${t.v}`}renderRows(t){return o`<dl>
      ${t.map(e=>o`<dt>${e.k}</dt>
            <dd class=${e.tone?`tone-${e.tone}`:""}>${this.renderValue(e)}</dd>`)}
    </dl>`}render(){let t=this.detail;if(!t)return c;let e=t.rows.filter(i=>!i.tech&&i.v.trim()),r=t.rows.filter(i=>i.tech&&i.v.trim()),s=t.side.filter(i=>i.v.trim());return o`
      ${t.kindLabel?o`<span class="kind">${t.kindLabel}</span>`:c}
      <h2>${t.title}</h2>
      ${t.body?.trim()?o`<section>
              <h3>${t.bodyTitle}</h3>
              <div
                class="body"
                @escurel-wikilink=${i=>this.send({type:"open-wikilink",wikilink:i.detail})}
              >${U(t.body)}</div>
            </section>`:c}
      ${t.summary?.trim()?o`<p class="summary ${t.needsYou?"needs-you":""}">
              ${t.needsYou?o`<span class="needs">Needs you</span>`:c}${t.summary}
            </p>`:c}
      ${t.links?.length?o`<nav class="links" aria-label="Go to">
              ${t.links.map(i=>o`<button
                    class="link-button"
                    data-link=${i.id}
                    @click=${()=>this.send({type:"open-link",nodeId:this.nodeId??"",link:i.id})}
                  >
                    ${i.label}
                  </button>`)}
            </nav>`:c}
      ${this.renderActions(t.actions)}
      <div class="cols">
        ${e.length?o`<section class="fields">${this.renderRows(e)}</section>`:c}
        ${s.length?o`<section class="side fields">
                <h3>${t.sideTitle}</h3>
                ${this.renderRows(s)}
              </section>`:c}
        ${t.body?.trim()?o`<section>
                <h3>${t.bodyTitle}</h3>
                <div class="body">${t.body}</div>
              </section>`:c}
      </div>
      ${r.length?o`<details class="tech">
              <summary>Technical details</summary>
              ${this.renderRows(r)}
            </details>`:c}
    `}};customElements.get("escurel-thread-inspector")||customElements.define("escurel-thread-inspector",We);var Ve=class extends b{constructor(){super(...arguments);this.onKeydown=e=>{e.key!=="Escape"||e.defaultPrevented||!this.shown||this.emit({type:"focus-canvas",rootEventId:this.shown.rootEventId})}}static{this.properties={shown:{attribute:!1}}}static{this.styles=[$,k`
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
    `]}connectedCallback(){super.connectedCallback(),this.addEventListener("keydown",this.onKeydown)}disconnectedCallback(){this.removeEventListener("keydown",this.onKeydown),super.disconnectedCallback()}emit(e){this.dispatchEvent(new CustomEvent("escurel-message",{detail:e,bubbles:!0,composed:!0}))}onInspectorMessage(e){e.stopPropagation();let r=this.shown,s=e.detail;r&&(s.type!=="start-skill"&&s.type!=="view-skill"&&s.type!=="run-control"&&s.type!=="open-link"&&s.type!=="open-wikilink"||this.emit({type:"details-action",rootEventId:r.rootEventId,message:s}))}render(){let e=this.shown,r=o`<button
      class="explain"
      aria-label="Explain this view"
      title="Explain this view"
      @click=${()=>this.emit({type:"explain-view"})}
    >Explain this view</button>`;return e?o`${r}<escurel-thread-inspector
      .nodeId=${e.nodeId}
      .detail=${e.detail}
      @escurel-message=${this.onInspectorMessage}
    ></escurel-thread-inspector>`:o`${r}<div class="empty">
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
      </div>`}};customElements.get("escurel-details")||customElements.define("escurel-details",Ve);var xe=class extends b{static{this.styles=[$,k`
      :host {
        padding: 12px 20px 40px;
      }
      .status {
        color: var(--escurel-muted);
      }
    `]}send(t){this.dispatchEvent(new CustomEvent("escurel-message",{detail:t,bubbles:!0,composed:!0}))}render(){return this.view?o`<escurel-augment
      .view=${{...this.view,forms:[],actions:[]}}
      @augment-action=${t=>this.send({type:"augment-action",id:t.detail.id})}
    ></escurel-augment>`:o`<div class="status">Loading…</div>`}};h([f({attribute:!1})],xe.prototype,"view",2);customElements.define("escurel-review-preview",xe);var w=class extends b{constructor(){super(...arguments);this.skills=[];this.instancesBySkill={};this.expandedSkills={};this.drafts=[];this.canListDrafts=!1;this.searchQuery="";this.searchHits=[];this.searching=!1;this.activeView={kind:"home"};this.rawMode=!1;this.rawContent="";this.saving=!1;this.statusMessage="";this.errorMessage="";this.loaded=!1}static{this.properties={transport:{attribute:!1},initialPageId:{type:String},initialSkillId:{type:String},initialDraftId:{type:String}}}get activePageId(){return this.activeView.kind==="page"?this.activeView.pageId:void 0}static{this.styles=[$,k`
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
    `]}updated(e){e.has("transport")&&this.transport&&this.transport!==this.lastTransport&&(this.lastTransport=this.transport,this.bootstrap())}async bootstrap(){let e=this.transport;if(e){this.errorMessage="";try{let[r,s]=await Promise.all([e.listTools().catch(()=>[]),e.listSkills()]);this.skills=s,this.canListDrafts=r.includes("list_drafts");let i=await Promise.all(s.map(async a=>{try{let l=await e.listInstances(a.id);return[a.id,l.instances]}catch{return[a.id,[]]}}));this.instancesBySkill=Object.fromEntries(i),this.canListDrafts?this.drafts=await e.listDrafts().catch(()=>[]):this.drafts=[],this.loaded=!0,this.initialPageId?await this.openPage(this.initialPageId):this.initialSkillId?this.openSkill(this.initialSkillId):this.initialDraftId&&await this.openDraft(this.initialDraftId)}catch(r){this.errorMessage=r instanceof Error?r.message:String(r)}}}async onSearchInput(e){let r=e.target.value;this.searchQuery=r;let s=r.trim();if(!s||!this.transport){this.searchHits=[];return}this.searching=!0;try{let i=await this.transport.search(s);this.searchHits=i.hits}catch(i){this.errorMessage=i instanceof Error?i.message:String(i)}finally{this.searching=!1}}async openPage(e){let r=this.transport;if(r){this.errorMessage="",this.statusMessage="",this.activeView={kind:"page",pageId:e},this.rawMode=!1;try{let[s,i]=await Promise.all([r.expand(e,!0,!0),r.neighbours(e,"both").catch(()=>({page_id:e,inbound:[],outbound:[]}))]);this.activePage=s,this.neighbours=i;let a=s.page?.skill??e.split("/")[1]??"",l=this.skills.find(d=>d.id===a)??tr(a);this.activePageModel=De(s,l),this.rawContent=s.content??s.body??""}catch(s){this.errorMessage=s instanceof Error?s.message:String(s)}}}openSkill(e){this.errorMessage="",this.statusMessage="",this.activeView={kind:"skill",skillId:e},this.rawMode=!1,this.activePage=void 0,this.activePageModel=void 0,this.neighbours=void 0}async openDraft(e){let r=this.transport;if(r){this.errorMessage="",this.statusMessage="",this.activeView={kind:"draft",draftId:e};try{this.activeDraft=await r.getDraft(e),this.neighbours=void 0}catch(s){this.errorMessage=s instanceof Error?s.message:String(s)}}}async openWikilink(e){let r=this.transport;if(r)try{let s=await r.resolve(e);s.exists&&s.page?.page_id?await this.openPage(s.page.page_id):this.errorMessage=`Unresolved wikilink: ${e}`}catch(s){this.errorMessage=s instanceof Error?s.message:String(s)}}async saveRaw(){let e=this.transport,r=this.activePage;if(!(!e||!r?.page?.page_id)){this.saving=!0,this.errorMessage="",this.statusMessage="";try{let s=this.skills.find(a=>a.id===r.page?.skill),i=await e.updatePage(r.page.page_id,this.rawContent,r.content_sha256??"",s?.autonomy);if(i.held_for_review)this.statusMessage="Change held for review as a pending draft.";else{let a=await e.expand(r.page.page_id,!0,!0);this.activePage=a;let l=a.page?.skill??r.page.skill,d=this.skills.find(u=>u.id===l)??tr(l);this.activePageModel=De(a,d),this.rawContent=a.content??a.body??"",this.statusMessage=`Saved${i.new_version?` (${i.new_version})`:""}.`}}catch(s){this.errorMessage=s instanceof Error?s.message:String(s)}finally{this.saving=!1}}}async approveDraft(e){if(this.transport)try{await this.transport.promoteDraft(e),this.drafts=this.drafts.filter(r=>r.draft_id!==e),this.statusMessage=`Draft ${e} approved.`,this.activeDraft=void 0,this.activeView={kind:"home"}}catch(r){this.errorMessage=r instanceof Error?r.message:String(r)}}async discardDraft(e){if(this.transport)try{await this.transport.discardDraft(e),this.drafts=this.drafts.filter(r=>r.draft_id!==e),this.statusMessage=`Draft ${e} discarded.`,this.activeDraft=void 0,this.activeView={kind:"home"}}catch(r){this.errorMessage=r instanceof Error?r.message:String(r)}}toggleSkillExpanded(e){this.expandedSkills={...this.expandedSkills,[e]:!this.expandedSkills[e]}}buildOverview(){let e=[{id:"open",title:"Skills",tone:"neutral",headline:`${this.skills.length} skill${this.skills.length===1?"":"s"}`,empty:"No skills loaded yet.",items:this.skills.slice(0,6).map(r=>({key:`skill:${r.id}`,label:r.title??r.id,detail:r.summary??r.description,tone:"neutral"}))}];return this.canListDrafts&&e.push({id:"decisions",title:"Pending Drafts",tone:this.drafts.length?"attention":"ok",headline:this.drafts.length?`${this.drafts.length} waiting for review`:"All caught up",empty:"No drafts waiting for review.",items:this.drafts.map(r=>({key:`draft:${r.draft_id}`,label:r.target_page_id,detail:r.reason??r.author,tone:"attention"}))}),{updatedAt:new Date().toISOString(),focusOn:!1,tiles:e}}buildContextDetails(){let e=this.activePage;if(!e?.page)return;let r=Object.entries(e.frontmatter??{}).slice(0,8).map(([s,i])=>({k:s,v:String(i??"")}));return{rootEventId:"explorer",nodeId:e.page.page_id,detail:{kindLabel:e.page.page_kind,title:typeof e.frontmatter.title=="string"?e.frontmatter.title:e.page.slug??e.page.page_id,rows:[...r,...e.page.last_written_by?[{k:"Last written by",v:e.page.last_written_by}]:[]],sideTitle:"Skill",side:[{k:"Skill",v:e.page.skill}]}}}onPageMessage(e){let r=e.detail;if(r.type==="show-raw")this.rawMode=!0;else if(r.type==="open-wikilink")this.openWikilink(r.wikilink);else if(r.type==="open-page"||r.pageId){let s=r.pageId;s&&this.openPage(s)}else if(r.type==="view-skill"){let s=this.activePage?.page?.skill;s&&this.openSkill(s)}}onOverviewMessage(e){let r=e.detail;r.type==="refresh"?this.bootstrap():r.type==="open"&&r.key&&(r.key.startsWith("skill:")?this.openSkill(r.key.slice(6)):r.key.startsWith("draft:")?this.openDraft(r.key.slice(6)):r.key.startsWith("page:")&&this.openPage(r.key.slice(5)))}renderCatalogue(){return o`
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

        ${this.searchQuery.trim()?o`
              <section>
                <div class="section-heading">
                  <span>Search results</span>
                  <span>${this.searching?"\u2026":this.searchHits.length}</span>
                </div>
                ${this.searchHits.length?this.searchHits.map(e=>o`
                        <button
                          class="search-hit"
                          @click=${()=>void this.openPage(e.page_id)}
                        >
                          <span class="hit-title">${e.slug??e.page_id}</span>
                          <span class="hit-snippet">${e.snippet}</span>
                        </button>
                      `):o`<p class="muted">No matching pages.</p>`}
              </section>
            `:c}

        <section>
          <div class="section-heading"><span>Skills</span></div>
          <ul class="list">
            ${this.skills.map(e=>{let r=this.instancesBySkill[e.id]??[],s=!!this.expandedSkills[e.id],i=this.activeView.kind==="skill"&&this.activeView.skillId===e.id;return o`
                <li class="skill-group">
                  <button
                    class=${`skill-row ${i?"active":""}`}
                    @click=${()=>{this.toggleSkillExpanded(e.id),this.openSkill(e.id)}}
                  >
                    <span>${s?"\u25BE":"\u25B8"} ${e.title??e.id}</span>
                    <span class="count-badge">${r.length}</span>
                  </button>
                  ${s?o`
                        <ul class="list instance-list">
                          ${r.map(a=>{let l=this.activeView.kind==="page"&&this.activeView.pageId===a.page_id,d=typeof a.frontmatter.title=="string"?a.frontmatter.title:a.page_id.split("/").pop()??a.page_id;return o`
                              <li>
                                <button
                                  class=${`instance-row ${l?"active":""}`}
                                  @click=${()=>void this.openPage(a.page_id)}
                                >
                                  <span>${d}</span>
                                </button>
                              </li>
                            `})}
                        </ul>
                      `:c}
                </li>
              `})}
          </ul>
        </section>

        ${this.canListDrafts?o`
              <section class="drafts-section">
                <div class="section-heading">
                  <span>Pending Drafts</span>
                  <span class="count-badge">${this.drafts.length}</span>
                </div>
                ${this.drafts.length?o`
                      <ul class="list">
                        ${this.drafts.map(e=>{let r=this.activeView.kind==="draft"&&this.activeView.draftId===e.draft_id;return o`
                            <li>
                              <button
                                class=${`draft-item ${r?"active":""}`}
                                @click=${()=>void this.openDraft(e.draft_id)}
                              >
                                <span>${e.target_page_id.split("/").pop()??e.draft_id}</span>
                              </button>
                            </li>
                          `})}
                      </ul>
                    `:o`<p class="muted">No pending drafts.</p>`}
              </section>
            `:c}
      </aside>
    `}renderDocument(){let e=this.activeView,r=o`
      ${this.errorMessage?o`<div class="banner error" role="alert">${this.errorMessage}</div>`:c}
      ${this.statusMessage?o`<div class="banner" role="status">${this.statusMessage}</div>`:c}
    `;if(e.kind==="home")return o`
        <main class="pane-document">
          ${r}
          <escurel-overview
            .view=${this.loaded?this.buildOverview():void 0}
            @escurel-message=${this.onOverviewMessage}
          ></escurel-overview>
        </main>
      `;if(e.kind==="skill"){let s=this.skills.find(a=>a.id===e.skillId),i=s?Rt(s,this.instancesBySkill[s.id]??[],[]):void 0;return o`
        <main class="pane-document">
          ${r}
          <escurel-skill-page
            .model=${i}
            @escurel-message=${a=>{a.detail.type==="open-page"&&a.detail.pageId&&this.openPage(a.detail.pageId)}}
          ></escurel-skill-page>
        </main>
      `}if(e.kind==="draft"){let s=this.activeDraft;return o`
        <main class="pane-document">
          ${r}
          ${s?o`
                <div class="draft-header">
                  <div>
                    <strong>Draft: ${s.target_page_id}</strong>
                    <div class="muted">
                      ${s.author}${s.reason?` \xB7 ${s.reason}`:""}
                    </div>
                  </div>
                  <div class="toolbar-actions">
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
                <div class="draft-diff">
                  <div class="section-heading"><span>Proposed content</span></div>
                  <pre>${s.content}</pre>
                </div>
              `:o`<p class="muted loading-note">Loading draft…</p>`}
        </main>
      `}return o`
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
        ${r}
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
                @escurel-message=${this.onPageMessage}
              ></escurel-page-as-ui>
            `}
      </main>
    `}renderContextRail(){let e=this.buildContextDetails(),r=this.neighbours?.inbound??[],s=this.neighbours?.outbound??[],i=this.activePage,a=this.activeView,l=a.kind==="skill"?this.skills.find(d=>d.id===a.skillId):void 0;return o`
      <aside class="pane-context" aria-label="Context rail">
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
                      `:l?o`
                          <dt>Skill</dt>
                          <dd>${l.id}</dd>
                          <dt>Records</dt>
                          <dd>${(this.instancesBySkill[l.id]??[]).length}</dd>
                          <dt>Review</dt>
                          <dd>${l.autonomy??"review"}</dd>
                        `:o`
                          <dt>Skills</dt>
                          <dd>${this.skills.length}</dd>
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
                  <dd>${this.skills.find(d=>d.id===i.page?.skill)?.autonomy??"review"}</dd>
                  ${i.content_sha256?o`<dt>SHA-256</dt>
                        <dd>${i.content_sha256.slice(0,16)}</dd>`:c}
                </dl>
              </div>
            `:c}

        <div class="context-card">
          <h3>Backlinks (${r.length})</h3>
          ${r.length?o`
                <ul class="list">
                  ${r.map(d=>o`
                      <li>
                        <button
                          class="edge-link"
                          @click=${()=>void this.openPage(d.page_id)}
                        >
                          <span>← ${d.title??d.page_id}</span>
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
                          @click=${()=>void this.openPage(d.page_id)}
                        >
                          <span>→ ${d.title??d.page_id}</span>
                        </button>
                      </li>
                    `)}
                </ul>
              `:o`<p class="muted">No outbound links.</p>`}
        </div>
      </aside>
    `}render(){return o`
      <div class="shell">
        ${this.renderCatalogue()} ${this.renderDocument()} ${this.renderContextRail()}
      </div>
    `}};h([f({attribute:!1})],w.prototype,"transport",2),h([f({type:String})],w.prototype,"initialPageId",2),h([f({type:String})],w.prototype,"initialSkillId",2),h([f({type:String})],w.prototype,"initialDraftId",2),h([y()],w.prototype,"skills",2),h([y()],w.prototype,"instancesBySkill",2),h([y()],w.prototype,"expandedSkills",2),h([y()],w.prototype,"drafts",2),h([y()],w.prototype,"canListDrafts",2),h([y()],w.prototype,"searchQuery",2),h([y()],w.prototype,"searchHits",2),h([y()],w.prototype,"searching",2),h([y()],w.prototype,"activeView",2),h([y()],w.prototype,"activePage",2),h([y()],w.prototype,"activePageModel",2),h([y()],w.prototype,"activeDraft",2),h([y()],w.prototype,"neighbours",2),h([y()],w.prototype,"rawMode",2),h([y()],w.prototype,"rawContent",2),h([y()],w.prototype,"saving",2),h([y()],w.prototype,"statusMessage",2),h([y()],w.prototype,"errorMessage",2),h([y()],w.prototype,"loaded",2);function tr(n){return{id:n||"page",description:"",required_frontmatter:[],optional_frontmatter:[],is_event_typed:!1,visibility:"public",owner_field:null,backend:{kind:"git"},capabilities:{writable:!0,granularity:"page",search:"hybrid",supports_crdt:!1},layer:"overlay",autonomy:"review"}}customElements.get("escurel-knowledge-explorer")||customElements.define("escurel-knowledge-explorer",w);function zo(n,t){let e=document.createElement("escurel-knowledge-explorer");return t.initialPageId&&(e.initialPageId=t.initialPageId),e.transport=new ae({workspace:t.workspace}),n.replaceChildren(e),e}export{Ve as EscurelDetails,w as EscurelKnowledgeExplorer,K as EscurelOverview,L as EscurelPageAsUi,xe as EscurelReviewPreview,ee as EscurelSkillPage,Un as NIDOREL_LIGHT_CSS,vr as NIDOREL_LIGHT_TOKENS,ae as TauriTransport,dt as buildListInstancesArgs,at as fieldRows,zo as mountEscurelExplorer,ut as normalizeNeighbours,oe as splitButton,$ as theme,ct as toServerNeighbourDirection,lt as unwrapMcpToolResult};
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
*/
