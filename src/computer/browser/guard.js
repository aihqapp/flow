// Passed to dom.js only in the isolated plan world. No page-provided
// handler is a trusted selection, draft or submit operation.
((request, snap, elements, {clean, visible, publicText, forms, clip, vector}) => {
    const state = globalThis.__flowPlan ??= (() => {
        const ids = new WeakMap();
        let sequence = 0;
        const id = el => {
            if (!ids.has(el)) ids.set(el, ++sequence);
            return String(ids.get(el));
        };
        // Retiring the identity of a detached ancestor invalidates every
        // descendant even if it was reinserted before the next observation.
        const changed = records => {
            for (const record of records) {
                for (const old of record.removedNodes) ids.delete(old);
                if (record.type === "attributes") ids.delete(record.target);
                const link = record.target.closest?.("a[href]");
                if (link) ids.delete(link);
            }
        };
        const observer = new MutationObserver(changed);
        observer.observe(document, {subtree:true, childList:true, attributes:true,
            attributeFilter:["href","src","srcset","target","form","action","formaction","method","formmethod","enctype","name","readonly","autocomplete","aria-label","aria-labelledby","type","role","disabled","aria-disabled","inert","hidden"]});
        const result = {id, drain:() => changed(observer.takeRecords()), lost:false};
        document.addEventListener("visibilitychange", () => { if (document.hidden) result.lost = true; });
        return result;
    })();
    state.drain();
    if (!snap.visible || state.lost || window !== top || document.querySelector("dialog[open],[aria-modal=true]"))
        return {blocked:true};

    const groupSelector = '[role=tabpanel],[role=group],[role=row],section,fieldset,nav,form,tr';
    const parent = el => {
        const chain = [innerWidth, innerHeight, devicePixelRatio, visualViewport?.scale];
        for (let p = el.parentElement; p; p = p.parentElement) chain.push(state.id(p));
        return chain.join(".");
    };
    const box = el => {
        const r = el.getBoundingClientRect();
        const bounds = [Math.ceil(r.left),Math.ceil(r.top),Math.floor(r.right),Math.floor(r.bottom)];
        const [x,y,right,bottom] = bounds;
        const inside = x >= 0 && y >= 0 && right <= innerWidth && bottom <= innerHeight
            && right-x >= 4 && bottom-y >= 4;
        const hit = inside && el.contains(document.elementFromPoint((x+right)/2,(y+bottom)/2));
        return {bounds:[x,y,right-x,bottom-y],hit};
    };
    const context = el => {
        const p = el.parentElement?.closest(groupSelector);
        return clean(p?.getAttribute("aria-label") || publicText(p?.querySelector(":scope > legend,:scope > h1,:scope > h2,:scope > th")));
    };
    const mapped = new Map();
    const outline = [];
    const append = (el, item) => {
        const ref = state.id(el);
        mapped.set(ref,el);
        outline.push({...item,ref,parent:parent(el),within:context(el),...box(el)});
    };
    for (let index = 0; index < elements.length; index++) {
        const el = elements[index], item = snap.outline[index];
        const anchor = el instanceof HTMLAnchorElement;
        const nativeToggle = el instanceof HTMLInputElement && ["checkbox","radio"].includes(el.type);
        const toggle = nativeToggle || ["checkbox","radio","switch"].includes(el.getAttribute("role"));
        const checked = el.getAttribute("aria-checked");
        let value = "";
        if (nativeToggle) {
            if (!el.indeterminate && (checked === null || checked === String(el.checked)))
                value = el.checked ? "on" : "off";
        } else if (toggle && (checked === "true" || checked === "false")) {
            value = checked === "true" ? "on" : "off";
        }
        const selectable = el.getAttribute("role") === "tab";
        // Even a visually plausible submitter, button or empty field may
        // execute arbitrary script. Retain metadata to detect changes only.
        const role = anchor ? "link" : toggle ? "switch" : selectable ? "tab"
            : item.editable || item.kind === "select" ? "field" : "button";
        const declared = clean(el.getAttribute("role")).toLowerCase();
        let link = anchor && (!declared || declared === "link")
            && el.hasAttribute("href") && !el.hasAttribute("download")
            && !el.hasAttribute("ping") && (!el.target || el.target === "_self");
        const selected = selectable ? el.getAttribute("aria-selected") : null;
        // An element ID is an implementation detail. Keep an unlabeled
        // link sparse until we have a visible or accessible name.
        let name = item.name;
        if (anchor) {
            const ids = clean(el.getAttribute("aria-labelledby"));
            const referenced = ids && ids.split(" ").map(id => {
                const matches = document.querySelectorAll("#" + CSS.escape(id));
                // Broken or duplicate label references conflict with binding.
                // Do not reinterpret the link as missing a visual label.
                if (matches.length !== 1) {
                    link = false;
                    return "";
                }
                return publicText(matches[0]);
            }).join(" ");
            name = clean(referenced || el.getAttribute("aria-label") || publicText(el)
                || el.querySelector("img[alt]")?.alt || el.title);
        }
        append(el, {name,role,enabled:item.enabled,destination:link ? item.href : "",
            value,
            selected:selected === "true" ? true : selected === "false" ? false : null,
            form:item.form, submitter:item.submitter});
    }
    for (const el of document.querySelectorAll("h1,h2,h3,h4,h5,h6,[role=heading],output,p,[role=status],fieldset,section,[role=tabpanel],[role=group],canvas,svg")) {
        if (!visible(el) || el.closest("[inert],[aria-hidden=true],[contenteditable]") || elements.includes(el)) continue;
        const drawing = el.matches("canvas,svg");
        const group = el.matches(groupSelector);
        const value = drawing || group ? "" : clean(publicText(el));
        const name = clean(el.getAttribute("aria-label") || (group && publicText(el.querySelector(":scope > legend,:scope > h1,:scope > h2"))) || value);
        if (!name && !drawing) continue;
        const role = drawing ? "canvas" : group ? "group" : el.matches("h1,h2,h3,h4,h5,h6,[role=heading]") ? "heading" : "text";
        append(el,{name,value,role,enabled:true});
        if (outline.length > 500) return {oversize:true};
    }
    // Read the complete SVG rectangle inventory when it is representable.
    // Geometry is evidence only. The page does not supply a trusted tool.
    const surfaces = outline.filter(row => row.role === "canvas");
    const drawing = () => {
        if (surfaces.length !== 1 || !surfaces[0].hit) return null;
        const el = mapped.get(surfaces[0].ref);
        if (!(el instanceof SVGSVGElement) || el.children.length > 512) return null;
        const transform = el.getScreenCTM();
        if (!transform || transform.a !== transform.d || transform.a <= 0 || transform.b || transform.c) return null;
        const objects = [];
        for (const item of el.children) {
            if (!(item instanceof SVGRectElement) || item.hasAttribute("transform")
                || getComputedStyle(item).transform !== "none" || item.rx.baseVal.value || item.ry.baseVal.value)
                return null;
            const r = item.getBoundingClientRect();
            objects.push([r.left,r.top,r.width,r.height].map(Math.round));
        }
        return {bounds:surfaces[0].bounds, transform:[transform.a, transform.e, transform.f], objects};
    };
    const editor = vector?.(state, outline, append, clean, request);
    const applyForm = forms?.(state, outline, mapped);
    if (outline.length > 500) return {oversize:true};
    if (state.capture && request.op === "observe" && request.inspectLinks !== "verify") {
        state.capture.observer.disconnect();
        state.capture = null;
    }
    const snapshot = {...snap,outline,selection:"",tables:"", drawing:editor?.drawing ?? drawing(),
        projection:[scrollX, scrollY, innerWidth, innerHeight, devicePixelRatio, visualViewport?.scale],
        clipSafe: (request.inspectLinks || request.visual) ? clip(request,state,outline,mapped) : false,
        root:state.id(document.documentElement)};
    if (request.op === "observe") {
        state.last = JSON.stringify(snapshot);
        return editor?.mask ? {...snapshot,bitmapMask:editor.mask} : snapshot;
    }
    if (state.last !== JSON.stringify(snapshot) || request.url !== location.href) {
        state.drag?.cancel();
        return false;
    }
    if (request.op === "draw_rectangle") {
        const accepted = editor?.apply(request);
        if (accepted !== true || request.phase === "pointerup") {
            state.last = null;
            state.drag?.cancel();
        }
        return accepted === undefined ? false : accepted;
    }
    state.last = null;
    if (request.op === "draft" || request.op === "submission") return applyForm?.(request) ?? false;
    // Target is always a reviewed absolute URL. Assign via the isolated
    // Location binding, never dispatch a site's click handlers or a pointer.
    if (request.op === "navigate") {
        let destination;
        try { destination = new URL(request.destination); }
        catch { return false; }
        if (destination.href !== request.destination || !["https:", "http:"].includes(destination.protocol)
            || destination.username || destination.password) return false;
        if (request.ref) {
            const el = mapped.get(request.ref);
            const row = outline.find(c => c.ref === request.ref);
            if (!el?.isConnected || !row?.enabled || !row.hit || row.destination !== request.destination
                || row.parent !== request.parent || row.role !== "link" || el.href !== request.destination)
                return false;
            if (!row.name || request.visual) {
                const stamp = state.capture;
                state.capture = null;
                stamp?.observer.disconnect();
                if (row.name || !request.visual || !snapshot.clipSafe || !stamp?.verified
                    || stamp.ref !== row.ref) return false;
                const age = performance.now() - stamp.at;
                if (!(age >= 0 && age <= 100)) return false;
            }
        }
        location.assign(request.destination);
        return true;
    }
    if (request.op === "scroll" && Number.isSafeInteger(request.y)) {
        scrollTo({top:request.y,behavior:"instant"});
        return true;
    }
    return false;
})
