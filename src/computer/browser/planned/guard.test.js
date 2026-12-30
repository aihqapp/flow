// Run with node --test src/computer/browser/planned/guard.test.js.
// Fixture DOM objects exercise the actual isolated-world guards in one turn.
// There is no browser process, website or recording of an existing page.
const {test} = require("node:test");
const assert = require("node:assert/strict");
const {readFileSync} = require("node:fs");
const {join} = require("node:path");
const vm = require("node:vm");
const script = name => readFileSync(join(__dirname, "..", name), "utf8");

function fixture() {
    const actions = [], pending = [];
    let animationQueries = 0, now = 1000, overlap = null, duringClip = null;
    const page = "https://example.org/", destination = page + "reference";
    class HTMLElement {
        constructor(attrs = {}) { this.attrs = attrs; this.isConnected = true; }
        getAttribute(key) { return this.attrs[key] ?? null; }
        querySelector() { return null; }
        hasAttribute(key) { return key in this.attrs; }
        getClientRects() { return [this.getBoundingClientRect()]; }
        getBoundingClientRect() { return {left:20, right:160, top:10, bottom:60}; }
        checkVisibility() { return true; }
        contains(hit) { return hit === this; }
        matches() { return false; }
        closest() { return null; }
        click() { throw Error("page click handler called"); }
    }
    class HTMLAnchorElement extends HTMLElement {
        constructor() {
            super({"aria-label":"Continue",href:destination});
            this.localName = "a";
            this.href = destination;
        }
    }
    class HTMLInputElement extends HTMLElement {}
    class HTMLFormElement extends HTMLElement {
        get action() { return this.attrs.action; }
        get elements() { return this.members; }
    }
    const deliveries = [];
    let responder = () => {throw Error("Unexpected POST");};
    const group = new HTMLElement({"aria-label":"Pages"});
    group.closest = selector => selector.includes("nav") ? group : null;
    let element = new HTMLAnchorElement(), covered = false;
    element.parentElement = group;
    const document = {
        title:"Pages", body:{}, documentElement:{},
        querySelector:() => null,
        querySelectorAll:selector => selector==="*" ? [group,element,...(overlap?[overlap]:[])]
            : selector.includes("a[href]") ? [element] : [],
        addEventListener() {}, getAnimations:() => { animationQueries++; return []; },
        createTreeWalker:() => ({nextNode:() => false}),
        elementFromPoint:() => covered ? null : element,
    };
    const world = {
        document, HTMLElement, HTMLAnchorElement, HTMLInputElement, URL, CSS:{escape:s => s},
        performance:{now:() => now},
        getComputedStyle:() => ({content:"none",boxShadow:"none",textShadow:"none",filter:"none",
            backgroundImage:"none",clipPath:"none",maskImage:"none",opacity:"1",outlineStyle:"none"}),
        HTMLButtonElement:class {}, HTMLFormElement,
        navigator:{serviceWorker:{controller:null}}, URLSearchParams, AbortSignal, TextDecoder,
        fetch(url, init) {
            deliveries.push({url,init});
            return responder(url,init);
        },
        MutationObserver:class {
            constructor(callback){this.callback=callback;}
            observe(node,options){if(options.characterData) duringClip=this.callback;}
            disconnect(){if(duringClip===this.callback) duringClip=null;}
            takeRecords() { return pending.splice(0); }
        },
        NodeFilter:{}, getSelection:() => "",
        scrollX:0, scrollY:0, innerWidth:600, innerHeight:400, devicePixelRatio:2,
        visualViewport:{scale:1}, location:{href:page,assign:url => actions.push(url)},
    };
    world.window = world.top = world;
    const run = vm.runInNewContext(`(cmd => ${script("dom.js")}(cmd, ${script("guard.js")}, ${script("forms.js")}, ${script("clip.js")}))`, world);
    const snapshot = () => run({op:"observe"}).outline[0];
    const row = snapshot();
    const command = {op:"navigate",url:page,ref:row.ref,parent:row.parent,destination};
    return {
        actions, run, command, destination, snapshot,
        animationQueries:() => animationQueries,
        advance(ms) { now += ms; },
        transientOverlay() { duringClip?.([{type:"childList"}]); },
        overlap() {
            overlap = new HTMLElement();
            // A pointer-transparent label. Center and every corner still hit the link.
            overlap.getBoundingClientRect = () => ({left:30,right:70,top:13,bottom:22});
        },
        deliveries,
        field() {
            const form = new HTMLFormElement({action:page+"save", method:"post"});
            element = new HTMLInputElement({"aria-label":"Title", name:"subject"});
            Object.assign(element,{type:"text",name:"subject",localName:"input",parentElement:form,form,value:""});
            form.members = [element];
            return {element,form};
        },
        respond(callback) { responder = callback; },
        intercept() { world.navigator.serviceWorker.controller = {}; },
        protected() { document.querySelector = () => new HTMLElement(); },
        cover() { covered = true; },
        removeLabel() { delete element.attrs["aria-label"]; element.id="Continue"; },
        conflict() { element.attrs.role = "button"; },
        ambiguousLabel() {
            element.attrs["aria-labelledby"] = "duplicate";
            const query = document.querySelectorAll;
            document.querySelectorAll = selector => selector === "#duplicate" ? [{}, {}] : query(selector);
        },
        replace() { element = new HTMLAnchorElement(); element.parentElement = group; },
        moveBack() { pending.push({target:document.documentElement,removedNodes:[group],type:"childList"}); },
        redirect() { element.href = page + "other"; },
        toggle() {
            element = new HTMLInputElement({"aria-label":"Hints"});
            element.parentElement=group;
            element.localName="input";
            element.type="checkbox";
            element.checked=false;
            return element;
        },
    };
}

test("A14 uses the exact destination once without triggering page handlers", () => {
    const f = fixture();
    assert.equal(f.run(f.command),true);
    assert.equal(f.run(f.command),false);
    assert.deepEqual(f.actions,[f.destination]);
});

for (const change of ["cover", "replace", "moveBack", "redirect"]) {
    test(`A23 rejects ${change} in the same turn as dispatch`, () => {
        const f = fixture();
        f[change]();
        assert.equal(f.run(f.command),false);
        assert.deepEqual(f.actions,[]);
    });
}

test("A4 reads a native checkbox and withholds conflicting or mixed state", () => {
    const f = fixture(), input = f.toggle();
    assert.equal(f.snapshot().value,"off");
    input.checked=true;
    assert.equal(f.snapshot().value,"on");
    input.indeterminate=true;
    assert.equal(f.snapshot().value,"");
    input.indeterminate=false;
    input.attrs["aria-checked"]="false";
    assert.equal(f.snapshot().value,"");
    assert.deepEqual(f.actions,[]);
});

test("A26 cannot fall back to legacy fill, submit or click", () => {
    for (const op of ["fill","submit","click"]) {
        const f = fixture();
        assert.equal(f.run({...f.command,op}),false);
        assert.deepEqual(f.actions,[]);
    }
});

test("A18 an internal ID cannot replace a missing link label", () => {
    const f = fixture();
    f.removeLabel();
    const row = f.snapshot();
    assert.equal(row.name,"");
    assert.equal(row.destination,f.destination);
    assert.deepEqual(f.actions,[]);
});

test("A18 conflicting roles or duplicated label IDs withhold navigation", () => {
    for (const change of ["conflict", "ambiguousLabel"]) {
        const f = fixture();
        f[change]();
        const row = f.snapshot();
        assert.equal(row.destination, "");
        assert.equal(f.run({...f.command, ref:row.ref, parent:row.parent}), false);
        assert.deepEqual(f.actions, []);
    }
});

test("A14 rejects unreviewed URL normalization and non-public schemes", () => {
    for (const destination of ["https://example.org/a/../other", "file:///guide", "https://name@example.org/"]) {
        const f = fixture();
        assert.equal(f.run({op:"navigate", url:f.command.url, destination}), false);
        assert.deepEqual(f.actions, []);
    }
});

test("A15 structured document navigation never requests visual eligibility work", () => {
    const f = fixture();
    f.snapshot();
    assert.equal(f.run(f.command), true);
    assert.equal(f.animationQueries(),0);
    f.removeLabel();
    assert.equal(f.run({op:"observe"}).clipSafe, false);
    assert.equal(f.animationQueries(),0);
    assert.equal(f.run({op:"observe",inspectLinks:"capture"}).clipSafe, true);
    assert.equal(f.animationQueries(),1);
});

test("A18 rejects an unrelated overlay inside the crop even when all hit tests still pass", () => {
    const f = fixture();
    f.removeLabel();
    const start=f.run({op:"observe",inspectLinks:"capture"});
    assert.equal(start.clipSafe,true);
    assert.equal(f.run({op:"observe",inspectLinks:"verify"}).clipSafe,true);
    f.overlap();
    assert.equal(f.run({...f.command,visual:true}),false);
    const next=f.run({op:"observe",inspectLinks:"capture"});
    assert.equal(next.outline[0].hit,true);
    assert.equal(next.clipSafe,false);
    assert.deepEqual(f.actions,[]);
});

test("A19 delay in the browser counts from before capture through the final guard", () => {
    for (const delay of [50,51]) {
        const f=fixture();
        f.removeLabel();
        assert.equal(f.run({op:"observe",inspectLinks:"capture"}).clipSafe,true);
        f.advance(50);
        assert.equal(f.run({op:"observe",inspectLinks:"verify"}).clipSafe,true);
        f.advance(delay);
        assert.equal(f.run({...f.command,visual:true}),delay===50);
        assert.deepEqual(f.actions,delay===50?[f.destination]:[]);
    }
});

test("A19 an overlay added and removed during capture invalidates the frame", () => {
    const f=fixture();
    f.removeLabel();
    assert.equal(f.run({op:"observe",inspectLinks:"capture"}).clipSafe,true);
    f.transientOverlay();
    assert.equal(f.run({op:"observe",inspectLinks:"verify"}).clipSafe,false);
    assert.equal(f.run({...f.command,visual:true}),false);
    assert.deepEqual(f.actions,[]);
});

function formAction(f, role) {
    const state = f.run({op:"observe"});
    const row = state.outline.find(row => row.role === role);
    assert.ok(row, role);
    return {op:role,url:state.url,ref:row.ref,parent:row.parent,destination:row.destination,value:"Review & test"};
}

test("A26 draft is retained only inside the isolated world, never written to a site", () => {
    const f=fixture(), {element}=f.field();
    const command = formAction(f, "draft");
    assert.equal(f.run(command),true);
    assert.equal(f.run(command),false);
    assert.equal(f.run({op:"observe"}).outline.find(row => row.role==="draft").value,command.value);
    assert.equal(element.value,"");
    assert.deepEqual(f.deliveries,[]);
});


function reply(url, changes={}) {
    const response = new Response(
        JSON.stringify({field:"subject",value:"Review & test",receipt:"received-183",...changes}),
        {headers:{"Content-Type":"application/json"}});
    return {url,status:200,redirected:false,headers:response.headers,body:response.body};
}

test("A26 one reviewed form POST binds method, recipient, payload and response without triggering page handlers", async () => {
    const f = fixture(), {element, form} = f.field();
    f.respond(async url => reply(url));
    const command = formAction(f, "submission");
    assert.equal(command.destination,"POST https://example.org/save · subject");
    assert.equal(await f.run(command),true);
    assert.equal(f.run(command),false);
    assert.equal(element.value,"");
    assert.equal(f.deliveries.length,1);
    const [{url,init}] = f.deliveries;
    assert.equal(url,form.action);
    assert.equal(init.method,"POST");
    assert.equal(init.credentials,"omit");
    assert.equal(init.redirect,"error");
    assert.equal(init.mode,"same-origin");
    assert.equal(init.body.toString(),"subject=Review+%26+test");
    const after = f.run({op:"observe"}).outline;
    const receipt = after.find(row => row.role==="confirmation");
    assert.equal(receipt.parent,command.ref);
    assert.equal(receipt.value,command.value);
    assert.equal(receipt.destination,command.destination);
    assert.equal(await f.run(command),false);
    assert.equal(f.deliveries.length,1);
});

test("A26 changed, covered, protected or ambiguous forms receive no input", async () => {
    for (const change of [
        f => f.cover(), f => f.protected(), f => f.intercept(),
        (_,el) => el.value = "other payload",
        (_,el) => el.name = "other",
        (_,el) => el.attrs.pattern = "[0-9]+",
        (_,el) => el.validity = {customError:true},
        (_,el) => el.attrs.maxlength = "2",
        (_,el) => el.attrs.formmethod = "get",
        (_,el,form) => form.attrs["accept-charset"] = "iso-8859-1",
        (_,el,form) => form.members.push({}),
        (_,el,form) => form.attrs.action = "https://example.org/different",
        (_,el,form) => form.attrs.method = "get",
        (_,el,form) => form.attrs.action = "https://different.example.org/save",
        (_,el,form) => form.attrs.action = "https://example.org/save?key=hidden"
    ]) {
        const f=fixture(), {element,form}=f.field();
        const command=formAction(f,"submission");
        change(f,element,form);
        assert.notEqual(await f.run(command),true);
        assert.deepEqual(f.deliveries,[]);
    }
});

test("A26 a generic success, redirected response, missing or mismatched receipt never verifies", async () => {
    for (const response of [
        url => reply(url,{field:"wrong"}), url => reply(url,{value:"wrong"}),
        url => reply(url,{receipt:""}), url => reply(url,{ok:false}),
        url => reply(url,{receipt:"x".repeat(8193)}), url => ({...reply(url),redirected:true}),
        url => ({...reply(url),status:204}), () => reply("https://example.org/other"),
        () => {throw Error("Lost acknowledgement");}
    ]) {
        const f=fixture();
        f.field();
        f.respond(response);
        const command=formAction(f,"submission");
        assert.notEqual(await f.run(command),true);
        const after = f.run({op:"observe"}).outline;
        assert.ok(!after.some(row => row.role==="confirmation"));
        assert.notEqual(await f.run(command),true);
        assert.equal(f.deliveries.length,1);
    }
});

// Independent page and isolated controller contexts sharing a fake DOM.
// Only the page gets a drawing primitive. The controller sends pointer events.
function vectorDocument(bitmap=false) {
    const events = [];
    let Board, timer, mutation, now=0;
    class PointerEvent {
        constructor(type,props) { Object.assign(this,{type,isTrusted:false},props); }
        preventDefault() { this.defaultPrevented = true; }
    }
    const bounds = (left,top,width,height) => ({left,top,width,height,right:left+width,bottom:top+height});
    class Element {
        constructor(localName,attrs={},box=bounds(0,0,20,20)) {
            Object.assign(this,{localName,attrs,box,children:[],childNodes:[],isConnected:true,textContent:"",style:{}});
        }
        getAttribute(name) { return this.attrs[name] ?? null; }
        getAttributeNames() { return Object.keys(this.attrs); }
        hasAttribute(name) { return name in this.attrs; }
        setAttribute(k,v) { this.attrs[k]=v; }
        closest() { return null; }
        matches() { return false; }
        get firstElementChild(){ return this.children[0]; }
        addEventListener(type,callback) { (this.listeners??={})[type]=callback; }
        dispatchEvent(event) {
            events.push([event.type,event.clientX,event.clientY]);
            event.target = this;
            this.listeners?.[event.type]?.(event);
            this.parentElement.listeners?.[event.type]?.(event);
            return !event.defaultPrevented;
        }
        appendChild(node) { this.children.push(node); node.parentElement=this; }
        contains(node) { return node === this || this.children.some(child=>child.contains(node)); }
        getBoundingClientRect() { return this.box; }
        getClientRects() { return [this.box]; }
    }
    class HTMLInputElement extends Element {}
    class HTMLCanvasElement extends Element {
        width=212; height=190; clientWidth=212; clientHeight=190;
        pixels=new Uint8Array(212*190*4);
        reads=0;
        setPointerCapture(id){ this.capture=id; }
        getContext(){
            return {
                getContextAttributes:()=>({alpha:false}),getTransform:()=>({isIdentity:!this.rotated}),
                getImageData:()=>{
                    this.reads++;
                    if(this.tainted) throw Error("tainted");
                    return {data:this.pixels.slice()};
                },
                fillRect:()=>this.pixels.fill(255),
                strokeRect:(left,top,width,height)=>{
                    const paint=(x,y)=>{
                        let index=4*(Math.floor(y)*this.width+Math.floor(x));
                        this.pixels.fill(0,index,index+3);
                    };
                    for(let i=0;i<=width;i++){ paint(left+i,top);paint(left+i,top+height); }
                    for(let j=0;j<=height;j++){ paint(left,top+j);paint(left+width,top+j); }
                },
            };
        }
    }
    class SVGSVGElement extends Element {
        setPointerCapture(id){ this.capture = id; }
        getScreenCTM() { return {a:1,d:1,e:this.box.left,f:this.box.top,...this.rotation,
            inverse() {return {x:-this.e,y:-this.f};}}; }
    }
    class SVGRectElement extends Element {
        constructor() {
            super("rect");
            this.rx = this.ry = {baseVal:{value:0}};
            this.style = {stroke:"rgb(0, 0, 0)",strokeWidth:"2px",fill:"none",
                strokeOpacity:"1",strokeDasharray:"none",strokeLinejoin:"miter"};
        }
        getBoundingClientRect() {
            const {left,top} = this.parentElement.box;
            return bounds(left+Number(this.attrs.x),top+Number(this.attrs.y),Number(this.attrs.width),Number(this.attrs.height));
        }
    }
    const toolbar = new Element("nav",{"aria-controls":"sheet"});
    const radio = new HTMLInputElement("input");
    Object.assign(radio,{checked:true,type:"radio",name:"shape",labels:[{innerText:"Rectangle"}],value:"rectangle"});
    toolbar.appendChild(radio);
    toolbar.querySelectorAll = () => radio.checked ? [radio] : [];
    const name = bitmap ? "raster-board" : "vector-board";
    const page = {HTMLElement:Element,SVGSVGElement,HTMLCanvasElement,
        customElements:{define(tag,ctor){assert.equal(tag,name);Board=ctor;}},
        DOMPoint:class {
            constructor(x,y){Object.assign(this,{x,y});}
            matrixTransform(matrix){return {x:this.x+matrix.x,y:this.y+matrix.y};}
        }};
    vm.runInNewContext(script(bitmap?"editor/raster.js":"editor/rectangle.js"),page);
    const host = new Board();
    Object.assign(host,{localName:name,box:bounds(40,60,212,190),matches:s=>s===":defined"});
    host.style.backgroundColor = "rgb(255, 255, 255)";
    Object.assign(host,{isContentEditable:true,contentEditable:"true",scrollWidth:212,scrollHeight:190});
    const svg = bitmap ? new HTMLCanvasElement("canvas",{"aria-label":"Paint"},host.box)
        : new SVGSVGElement("svg",{"aria-label":"Board"},host.box);
    svg.id = "sheet";
    host.appendChild(svg);
    const extras = [];
    const document = {
        documentElement:{}, styleSheets:[], getAnimations:()=>[], addEventListener(){},
        scripts:[new Element("script")],
        querySelector:s=> s.startsWith("iframe,") && document.frame,
        querySelectorAll:s=>({
            "canvas,svg":[svg],"[contenteditable]":[host],"[role=toolbar],[role=radiogroup]":[toolbar],
            "#sheet":[svg],"input":[radio],"*":[toolbar,radio,host,svg,...svg.children,...extras]
        }[s] ?? []),
        elementFromPoint:(x,y)=> y<60 ? radio : svg,
    };
    page.document = {...document,
        createElementNS:(ns,name)=>{
            assert.equal(ns,"http://www.w3.org/2000/svg");
            assert.equal(name,"rect");
            return new SVGRectElement();
        },
    };
    if (bitmap) host.connectedCallback();
    const world = {document,HTMLInputElement,HTMLCanvasElement,SVGSVGElement,SVGRectElement,HTMLElement:Element,PointerEvent,btoa,
        CSS:{escape:v=>v},navigator:{},HTMLAnchorElement:class {},
        setTimeout:fn=>{timer=fn;return fn;},clearTimeout:id=>{if(timer===id)timer=null;},performance:{now:()=>now},
        location:{href:"https://example.org/sheet"},getSelection:()=>({isCollapsed:true}),
        MutationObserver:class {
            constructor(fn){this.fn=fn;}
            observe(node,options){if(options.characterData)mutation=this.fn;}
            takeRecords(){return [];}
            disconnect(){if(mutation===this.fn) mutation=null;}
        },
        scrollX:0,scrollY:8,devicePixelRatio:2,visualViewport:{scale:1},innerWidth:640,innerHeight:480,
        getComputedStyle:node=>({transform:"none",rotate:"none",translate:"none",scale:"none",clipPath:"none",
            maskImage:"none",filter:"none",textShadow:"none",boxShadow:"none",opacity:"1",mixBlendMode:"normal",
            strokeOpacity:"1",strokeDasharray:"none",strokeLinejoin:"miter",strokeMiterlimit:"4",imageRendering:"pixelated",objectFit:"fill",
            backgroundImage:"none",visibility:"visible",position:"static",outlineStyle:"none",borderRadius:"0px",
            contentVisibility:"visible",backgroundColor:"rgba(0, 0, 0, 0)",...node.style})
    };
    world.window = world.top = world;
    const guard = vm.runInNewContext(script("guard.js"),world);
    const vector = vm.runInNewContext(script("vector.js"),world);
    const run = cmd => guard({raster:bitmap,...cmd},{visible:true,outline:[{name:"Rectangle",enabled:true,kind:"input"}]},[radio],
        {clean:s=>s?.trim()||"",publicText:()=>"",vector});
    const inspect = inspectBitmap=>run({op:"observe",inspectBitmap});
    const {ref,parent} = inspect().outline.at(-1);
    const action = {op:"draw_rectangle",phase:"pointerdown",ref,parent,url:world.location.href,rect:[106,115,80,80]};
    if(bitmap) action.inspectBitmap = "dispatch";
    return {svg,host,toolbar,radio,document,inspect,run,action,events,expire:()=>{now+=101;},
        event:phase=>run({...action,phase}),timeout:()=>timer?.(),mutate:()=>mutation?.(),
        cover(){ extras.push(new Element("span",{},bounds(48,68,2,2))); }};
}

test("A7 A25 one actual drag creates one SVG object and verifies fresh rendered geometry", ()=>{
    const f = vectorDocument();
    assert.equal(f.event("pointerdown"),true);
    assert.equal(f.event("pointermove"),true);
    assert.equal(f.svg.children.length,0);
    assert.equal(f.event("pointerup"),true);
    assert.deepEqual(f.events,[["pointerdown",106,115],["pointermove",186,195],["pointerup",186,195]]);
    assert.equal(f.svg.children.length,1);
    const rect = f.svg.children[0];
    assert.deepEqual(rect.attrs,{x:"66",y:"55",width:"80",height:"80",stroke:"black","stroke-width":"2",fill:"none"});
    assert.deepEqual(Array.from(f.inspect().drawing.objects[0]),f.action.rect);
    assert.equal(f.run(f.action),false);
    rect.attrs.width = "78";
    assert.equal(f.inspect().drawing.objects[0][2],78);
    rect.style.strokeOpacity = "0";
    assert.equal(f.inspect().drawing,null);
    rect.style.strokeOpacity = "1";
    f.svg.appendChild(new rect.constructor());
    assert.equal(f.inspect().drawing,null);
});

test("A7 A19 A24 vector authority requires active editor, tool, editability, coverage and identity", ()=>{
    for (const change of [
        f=>f.cover(), f=>f.host.contentEditable="false", f=>f.svg.rotation={c:1},
        f=>f.host.scrollWidth+=9, f=>f.svg.style.strokeDasharray="5px", f=>f.svg.style.strokeOpacity="0",
        f=>f.radio.checked=false, f=>f.radio.value="eraser", f=>f.radio.value="RECTANGLE",
        f=>f.toolbar.attrs["aria-controls"]="other",
        f=>f.document.frame=true, f=>f.host.attrs.onclick="sideEffect()", f=>f.svg.style.opacity="0",
        f=>f.document.scripts.length=0, f=>f.document.scripts.push({}), f=>f.host.matches=()=>false,
        f=>f.action.ref="replacement", f=>f.action.parent="other", f=>f.action.rect[0]++,
        f=>f.action.rect[3]--, f=>f.svg.box.left+=2,
    ]) {
        const f = vectorDocument();
        change(f);
        assert.equal(f.run(f.action),false,String(change));
        assert.equal(f.svg.children.length,0);
        assert.deepEqual(f.events,[]);
    }
});

test("A10 A19 every segment rechecks the binding and retires pending gestures without committing",()=>{
    for(const moving of [false,true]) for(const change of [
        f=>f.cover(), f=>f.radio.checked=false, f=>f.svg.rotation={b:1}, f=>f.timeout(),
        f=>f.host.attrs.onclick="sideEffect()", f=>f.mutate(), f=>f.action.rect[2]++
    ]) {
        const f=vectorDocument();
        assert.equal(f.event("pointerdown"),true);
        if(moving) assert.equal(f.event("pointermove"),true);
        change(f);
        assert.equal(f.event(moving?"pointerup":"pointermove"),false);
        f.timeout();
        assert.deepEqual(f.events.map(e=>e[0]),moving?["pointerdown","pointermove","pointercancel"]:["pointerdown","pointercancel"]);
        assert.equal(f.svg.children.length,0);
    }
    const f=vectorDocument();
    assert.equal(f.event("pointerdown"),true);
    assert.equal(f.event("pointerup"),false);
    assert.deepEqual(f.events.map(e=>e[0]),["pointerdown","pointercancel"]);
});

test("The pinned editor handles arbitrary manual drags without the adapter",()=>{
    const {svg}=vectorDocument();
    for(const [type,x,y,buttons] of [["pointerdown",162,96,1],["pointermove",149,134,1],["pointerup",110,157,0]]) {
        svg.dispatchEvent({type,clientX:x,clientY:y,buttons,button:0,pointerId:7,isPrimary:true,isTrusted:true,
            preventDefault(){this.defaultPrevented=true;}});
    }
    assert.equal(svg.capture,7);
    assert.deepEqual(svg.children[0].attrs,{x:"70",y:"36",width:"52",height:"61",stroke:"black","stroke-width":"2",fill:"none"});
});

test("The CSP pin matches the reviewed, separately loaded editor exactly",()=>{
    const digest = require("node:crypto").createHash("sha256").update(script("editor/rectangle.js")).digest("base64");
    assert.ok(script("lifecycle.rs").includes("'sha256-"+digest+"'"));
    assert.doesNotMatch(script("vector.js"),/appendChild|createElementNS|innerHTML|setAttribute/);
    assert.ok(!script("planned.rs").includes("editor/rectangle.js"));
});

test("A20 A25 browser bitmap reads no private pixels until requested and returns complete fresh evidence",()=>{
    const f=vectorDocument(true);
    assert.equal(f.inspect().drawing.bitmap,true);
    assert.equal(f.svg.reads,0);
    assert.equal(f.event("pointerdown"),false);
    assert.equal(f.svg.reads,0);
    f.inspect("capture");
    assert.ok(Buffer.from(f.inspect("verify").bitmapMask,"base64").every(v=>!v));
    for (const phase of ["pointerdown","pointermove","pointerup"]) assert.equal(f.event(phase),true);
    assert.equal(f.svg.reads,5);
    f.inspect("capture");
    const bits=Buffer.from(f.inspect("verify").bitmapMask,"base64");
    assert.equal(bits.length,Math.ceil(212*190/8));
    let ink=0;
    for(let k=0;k<212*190;k++){
        const x=k%212,y=Math.floor(k/212);
        const wanted=((x===66 || x===146) && y>=55 && y<=135)||((y===55 || y===135) && x>=66 && x<=146);
        const black=!!(bits[k>>3]&(1<<(k&7)));
        assert.equal(black,wanted);
        if(black)ink++;
    }
    assert.equal(ink,320);
    assert.equal(f.event("pointerdown"),false);
    assert.deepEqual(f.events.map(e=>e[0]),["pointerdown","pointermove","pointerup"]);
});

test("A19 A24 bitmap authority fails closed on taint, stale pixels, ambiguity and every stale segment",()=>{
    const tainted=vectorDocument(true);
    tainted.svg.tainted=true;
    assert.throws(()=>tainted.inspect("capture"),/tainted/);
    assert.deepEqual(tainted.events,[]);
    for(const change of [
        f=>f.svg.pixels[0]=119, f=>f.svg.pixels[3]=0, f=>f.svg.rotated=true,
        f=>f.svg.width++,f=>f.svg.style.imageRendering="auto",f=>f.radio.checked=false,
        f=>f.cover(),f=>f.document.frame=true,f=>f.document.scripts.pop(),f=>f.host.matches=()=>false
    ]){
        const f=vectorDocument(true);
        change(f);
        assert.equal(f.inspect("capture").drawing,null,String(change));
        assert.equal(f.event("pointerdown"),false);
        assert.deepEqual(f.events,[]);
    }
    for(const count of [0,1,2]){
        for(const change of [f=>f.expire(),f=>f.svg.pixels.fill(0,0,3),f=>f.mutate(),f=>f.cover()]){
            const f=vectorDocument(true);
            f.inspect("capture");
            f.inspect("verify");
            const phases=["pointerdown","pointermove","pointerup"];
            for(let i=0;i<count;i++) assert.equal(f.event(phases[i]),true);
            change(f);
            assert.equal(f.event(phases[count]),false,String(change));
            assert.deepEqual(f.events.map(e=>e[0]),count?[...phases.slice(0,count),"pointercancel"]:[]);
        }
    }
});
test("A19 bitmap evidence expiring during the final path check blocks that pointer event",()=>{
    const phases=["pointerdown","pointermove","pointerup"];
    for(const [count,phase] of phases.entries()) {
        const f=vectorDocument(true);
        f.inspect("capture");
        f.inspect("verify");
        for(const earlier of phases.slice(0,count)) assert.equal(f.event(earlier),true);
        const hit=f.document.elementFromPoint;
        let expired=false;
        f.document.elementFromPoint=(x,y)=>{
            if(x===185 && y===194){f.expire();expired=true;}
            return hit(x,y);
        };
        assert.equal(f.event(phase),false,phase);
        assert.ok(expired);
        f.timeout();
        assert.deepEqual(f.events.map(e=>e[0]),count?[...phases.slice(0,count),"pointercancel"]:[]);
        assert.ok(f.svg.pixels.every(v=>v===255));
    }
});
test("A24 only the reviewed bitmap editor gets the raster capability",()=>{
    const pin=require("node:crypto").createHash("sha256").update(script("editor/raster.js")).digest("base64");
    assert.ok(script("lifecycle.rs").includes("'sha256-"+pin+"'"));
    assert.doesNotMatch(script("vector.js"),/strokeRect|fillRect|putImageData|drawImage/);
    assert.ok(!script("planned.rs").includes("editor/raster.js"));
    const f=vectorDocument(true);
    assert.equal(f.run({op:"observe",raster:false}).drawing,null);
    assert.equal(f.svg.reads,0);
});
