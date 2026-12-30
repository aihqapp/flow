// Only loaded when Chrome enforces the exact audited editor script hash.
// The editor owns its model. The isolated adapter can deliver only a
// bounded, object-addressed pointer sequence to an upgraded drawing board.
((state, outline, append, clean, request) => {
    const bitmap = request.raster === true;
    if (request.op === "observe" && request.inspectBitmap !== "verify") state.bitmap?.retire();
    const surfaces = document.querySelectorAll("canvas,svg");
    const [surface] = surfaces;
    if (surfaces.length !== 1 || !(bitmap ? surface instanceof HTMLCanvasElement : surface instanceof SVGSVGElement) || !surface.id
        || !surface.isConnected || !surface.getAttribute("aria-label") || document.styleSheets.length
        || document.scripts.length !== 1 || document.scripts[0].hasAttribute("src")
        || document.querySelector("iframe,frame,object,embed,form,video,audio,template,dialog,link,meta[http-equiv],a[href]")
        || document.getAnimations().length || visualViewport?.scale !== 1
        || !getSelection()?.isCollapsed || navigator.serviceWorker?.controller
        || document.querySelectorAll("[contenteditable]").length !== 1) return;
    const host = surface.parentElement;
    // :defined reflects a live custom-element upgrade, not a page attribute.
    if (!(host instanceof HTMLElement) || host.localName !== (bitmap ? "raster-board" : "vector-board") || !host.matches(":defined")
        || !host.isContentEditable || host.contentEditable !== "true" || host.children.length !== 1
        || host.textContent.trim() || surface.closest("[inert],[hidden],[aria-hidden=true],[aria-readonly=true]")
        || host.contains(document.activeElement) || surface.children.length > 1) return;
    const bars = document.querySelectorAll('[role=toolbar],[role=radiogroup]');
    const [bar] = bars;
    if (bars.length !== 1 || bar.getAttribute("aria-controls") !== surface.id
        || document.querySelectorAll("#" + CSS.escape(surface.id)).length !== 1) return;
    const radios = Array.from(document.querySelectorAll("input"));
    const checked = radios.filter(el => el.checked);
    const [tool] = checked;
    if (checked.length !== 1 || !tool.name || !radios.every(el => bar.contains(el)
        && el.type === "radio" && el.name === tool.name && el instanceof HTMLInputElement)
        || tool.matches(":disabled") || tool.closest("[inert],[aria-disabled=true],[aria-hidden=true]")
        || tool.value !== "rectangle" || tool.labels?.length !== 1
        || clean(tool.labels[0].innerText).toLowerCase() !== "rectangle"
        || !outline.some(row => row.ref === state.id(tool) && row.enabled && row.hit
            && row.role === "switch" && row.value === "on" && row.name.toLowerCase() === "rectangle")) return;

    const {left:x,top:y,width:w,height:h} = surface.getBoundingClientRect();
    if (bitmap) {
        const style = getComputedStyle(surface);
        if (surface.width !== w || surface.height !== h || w*h > 1048576 || surface.childNodes.length
            || style.imageRendering !== "pixelated" || style.objectFit !== "fill"
            || surface.clientWidth !== w || surface.clientHeight !== h) return;
    } else {
        const matrix = surface.getScreenCTM();
        if (!matrix || matrix.a !== 1 || matrix.d !== 1 || matrix.b || matrix.c
            || matrix.e !== x || matrix.f !== y || surface.hasAttribute("viewBox")
            && (surface.viewBox.baseVal.width !== w || surface.viewBox.baseVal.height !== h)) return;
    }
    if (![x,y,w,h].every(Number.isSafeInteger) || w < 82 || h < 82 || w > 4096 || h > 4096
        || x < 0 || y < 0 || x+w > innerWidth || y+h > innerHeight
        || host.scrollWidth !== w || host.scrollHeight !== h) return;
    // Check the whole extent. A pointer-transparent overlay can conceal
    // damage even when all hit tests succeed.
    const overlaps = r => r.left < x+w && r.right > x && r.top < y+h && r.bottom > y;
    const nodes = document.querySelectorAll("*");
    if (nodes.length > 512) return;
    const white = "rgb(255, 255, 255)", transparent = "rgba(0, 0, 0, 0)";
    const solid = style => style.strokeOpacity === "1" && style.strokeDasharray === "none"
        && style.strokeLinejoin === "miter" && Number(style.strokeMiterlimit) >= 2;
    if (!bitmap && !solid(getComputedStyle(surface))) return;
    let paper = false;
    for (const node of nodes) {
        if (node.shadowRoot || node !== host && node.localName.includes("-") || node.hasAttribute("is")
            || node.getAttributeNames().some(name => /^on/i.test(name))) return;
        const style = getComputedStyle(node);
        if (style.transform !== "none" || style.translate !== "none" || style.rotate !== "none"
            || style.scale !== "none" || style.clipPath !== "none" || style.maskImage !== "none"
            || style.filter !== "none" || style.boxShadow !== "none" || style.textShadow !== "none"
            || style.opacity !== "1" || style.mixBlendMode !== "normal" || style.backgroundImage !== "none"
            || style.visibility !== "visible" || style.position !== "static"
            || style.outlineStyle !== "none" && node !== host) return;
        if (node.contains(surface)) {
            const r = node.getBoundingClientRect();
            if (r.left > x || r.top > y || r.right < x+w || r.bottom < y+h
                || style.borderRadius !== "0px" || style.contentVisibility !== "visible") return;
            if (node === host || node === surface) {
                if (r.left !== x || r.top !== y || r.width !== w || r.height !== h) return;
                if (style.backgroundColor === white) paper = true;
                else if (style.backgroundColor !== transparent) return;
            }
        } else if (!surface.contains(node) && Array.from(node.getClientRects()).some(overlaps)) return;
        for (const child of node.childNodes) {
            if (child.nodeType !== Node.TEXT_NODE || !child.data.trim()) continue;
            const range = document.createRange();
            range.selectNodeContents(child);
            if (Array.from(range.getClientRects()).some(overlaps)) return;
        }
    }
    if (!paper) return;
    for (const u of [x+.5,x+w-.5,x+w/2]) {
        for (const v of [y+.5,y+h-.5,y+h/2]) {
            if (!surface.contains(document.elementFromPoint(u,v))) return;
        }
    }
    // Never infer success from the request or a pointer receipt. Re-read
    // every live object, including paint, visibility and rendered geometry.
    const objects = [];
    for (const item of surface.children) {
        if (!(item instanceof SVGRectElement) || item.children.length
            || item.getAttributeNames().some(key => !["x","y","width","height","stroke","stroke-width","fill"].includes(key))) return;
        const style = getComputedStyle(item);
        const r = item.getBoundingClientRect();
        if (style.stroke !== "rgb(0, 0, 0)" || style.strokeWidth !== "2px" || style.fill !== "none"
            || !solid(style) || item.rx.baseVal.value || item.ry.baseVal.value
            || r.left < x+1 || r.top < y+1 || r.right > x+w-1 || r.bottom > y+h-1
            || ![r.left,r.top,r.width,r.height].every(Number.isSafeInteger)) return;
        objects.push([r.left,r.top,r.width,r.height]);
    }
    append(surface, {name:clean(surface.getAttribute("aria-label")),value:"",role:"canvas",enabled:true});
    const row = outline.at(-1);
    if (!row.hit) return;
    const transform = [x,y,w,h,scrollX,scrollY,innerWidth,innerHeight,devicePixelRatio,
        state.id(host),state.id(bar),state.id(tool)];
    const drawing = {ref:row.ref,tool:"rectangle",bounds:row.bounds,transform,objects,bitmap};
    if (bitmap && request.inspectBitmap) {
        const read = () => {
            // Read the entire live backing store using isolated built-ins.
            // No colors, alpha or antialiasing are discarded by this mask.
            const ctx = surface.getContext("2d");
            if (!ctx?.getTransform().isIdentity || ctx.getContextAttributes().alpha !== false) return;
            const {data} = ctx.getImageData(0,0,w,h);
            if (data.length !== 4*w*h) return;
            const bits = new Uint8Array(Math.ceil(w*h/8));
            for (let i=0,j=0;i<data.length;i+=4,j++) {
                const v=data[i];
                if ((v!==0 && v!==255) || data[i+1]!==v || data[i+2]!==v || data[i+3]!==255) return;
                if (!v) bits[j>>>3] |= 1 << (j&7);
            }
            return bits;
        };
        if (request.inspectBitmap === "capture" && request.op === "observe") {
            const stamp = {surface,at:performance.now(),verified:false,dirty:false};
            stamp.bits = read();
            if (!stamp.bits) return;
            stamp.retire = () => {
                stamp.dirty = true;
                stamp.observer.disconnect();
                clearTimeout(stamp.timer);
                stamp.bits.fill(0);
                if (state.bitmap === stamp) state.bitmap = null;
            };
            stamp.observer = new MutationObserver(stamp.retire);
            stamp.observer.observe(document,{subtree:true,attributes:true,childList:true,characterData:true});
            stamp.timer = setTimeout(stamp.retire,150);
            state.bitmap = stamp;
        } else {
            const stamp = state.bitmap;
            if (!stamp || stamp.surface !== surface || stamp.dirty || stamp.observer.takeRecords().length) return;
            const bits = read();
            if (!bits || bits.length !== stamp.bits.length || !bits.every((v,i)=>v===stamp.bits[i])) return;
            if (request.inspectBitmap === "verify" && request.op === "observe" && !stamp.verified) {
                stamp.verified = true;
                let raw = "";
                for(let i=0;i<bits.length;i+=8192)
                    raw += String.fromCharCode(...bits.subarray(i,i+8192));
                if (bits.some(Boolean)) stamp.retire();
                return {drawing,mask:btoa(raw)};
            }
            if (request.inspectBitmap !== "dispatch" || request.op !== "draw_rectangle"
                || !stamp.verified || bits.some(Boolean) || performance.now()-stamp.at > 100) return;
        }
    }
    return {drawing, apply(request) {
        const [u,v,width,height] = request.rect ?? [];
        if (bitmap && request.inspectBitmap !== "dispatch" || request.ref !== row.ref || request.parent !== row.parent || objects.length
            || width !== 80 || height !== 80 || u !== x+Math.floor((w-width)/2)
            || v !== y+Math.floor((h-height)/2) || !surface.isConnected || !tool.checked)
            return false;
        for (let delta=0;delta<=width;delta++)
            if (document.elementFromPoint(u+delta,v+delta) !== surface) return false;
        const {phase} = request;
        const send = (type,offset) => {
            const event = new PointerEvent(type,{
                bubbles:true,cancelable:true,pointerType:"mouse",pointerId:2147483646,isPrimary:true,
                button:type === "pointermove" ? -1 : 0,buttons:type === "pointerdown" || type === "pointermove" ? 1 : 0,
                clientX:u+offset,clientY:v+offset
            });
            // The path checks can consume the remaining frame lifetime.
            // A pending gesture may still be cancelled after expiry.
            if (bitmap && type !== "pointercancel") {
                const stamp = state.bitmap;
                if (!stamp?.verified || stamp.surface !== surface || stamp.dirty
                    || stamp.observer.takeRecords().length) return false;
                const age = performance.now()-stamp.at;
                if (!(age >= 0 && age <= 100)) return false;
            }
            return !surface.dispatchEvent(event) || null;
        };
        let drag = state.drag;
        if (phase === "pointerdown") {
            if (drag) return false;
            // DOM pointer events acquire no OS pointer. Retire the editor's
            // pending gesture on any change or lost transport without ever
            // committing a release at an unchecked destination.
            const clear = () => {
                state.drag = null;
                clearTimeout(drag.timer);
                drag.observer.disconnect();
            };
            const cancel = () => {
                if (state.drag !== drag) return;
                clear();
                state.last = null;
                send("pointercancel",0);
            };
            drag = state.drag = {surface,clear,cancel,expected:"pointermove",start:performance.now(),
                observer:new MutationObserver(cancel),timer:setTimeout(cancel,350)};
            drag.observer.observe(document,{subtree:true,attributes:true,childList:true,characterData:true});
            const accepted = send(phase,0);
            if (accepted === false) clear(); // No down was delivered.
            return accepted;
        }
        if (!drag || drag.surface !== surface || drag.expected !== phase
            || performance.now()-drag.start >= 350 || drag.observer.takeRecords().length) return false;
        if (phase === "pointermove") {
            drag.expected = "pointerup";
            return send(phase,width);
        }
        if (phase !== "pointerup") return false;
        const accepted = send(phase,width);
        if (accepted === false) return false; // The guard must cancel the held drag.
        drag.clear();
        state.bitmap?.retire();
        return accepted;
    }};
})
