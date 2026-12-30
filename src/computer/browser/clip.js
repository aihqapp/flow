// Loaded only for a sparse, authorized link. Reject even an element with
// pointer-events:none: it can paint over the label without changing any hit.
((request, state, outline, mapped) => {
    const links = outline.filter(row => row.role === "link" && !row.name);
    if (links.length !== 1 || !links[0].destination || !links[0].hit
        || document.querySelector("iframe,frame,object,embed,input,select,textarea,[contenteditable],canvas,video")
        || document.getAnimations().some(a => a.playState === "running")) return false;
    const row = links[0], el = mapped.get(row.ref);
    if (!el?.isConnected || el.getClientRects().length !== 1
        || el.querySelector("a,button,[role],[tabindex]")) return false;
    const [x,y,w,h] = row.bounds;
    const overlaps = r => r.left < x+w && r.right > x && r.top < y+h && r.bottom > y;
    const parents = new Set();
    for (let p=el.parentElement;p;p=p.parentElement) parents.add(p);
    const nodes = document.querySelectorAll("*");
    if (nodes.length > 1024) return false;
    for (const node of nodes) {
        if (node.shadowRoot || node.localName?.includes("-") || node.hasAttribute("is")) return false;
        const style = getComputedStyle(node);
        if (style.filter !== "none" || style.textShadow !== "none" || style.boxShadow !== "none"
            || style.outlineStyle !== "none") return false;
        if (el.contains(node)) continue;
        for (const pseudo of ["::before","::after"]) {
            const content = getComputedStyle(node,pseudo).content;
            if (content !== "none" && content !== "normal") return false;
        }
        if (!parents.has(node)) {
            if (Array.from(node.getClientRects()).some(overlaps)) return false;
        } else if (style.backgroundImage !== "none" || style.clipPath !== "none"
            || style.maskImage !== "none" || style.opacity !== "1") return false;
        // A bare sibling text node (including in display:contents) does
        // not have an element box. Check the painted text fragments too.
        for (const child of node.childNodes || []) {
            if (child.nodeType !== Node.TEXT_NODE || !child.data.trim()) continue;
            const range = document.createRange();
            range.selectNodeContents(child);
            if (Array.from(range.getClientRects()).some(overlaps)) return false;
        }
    }
    for (const u of [x+0.5,x+w-0.5]) {
        for (const v of [y+0.5,y+h-0.5]) {
            if (!el.contains(document.elementFromPoint(u,v))) return false;
        }
    }
    if (request.op === "observe" && request.inspectLinks === "capture") {
        // The same geometry on either side cannot rule out a transient
        // overlay across the actual screenshot. Retire this one-use stamp
        // on DOM changes, even if later snapshots appear unchanged.
        const stamp = {ref:row.ref, at:performance.now(), verified:false, dirty:false};
        stamp.observer = new MutationObserver(() => {
            stamp.dirty = true;
            stamp.observer.disconnect();
        });
        stamp.observer.observe(document,{subtree:true,childList:true,attributes:true,characterData:true});
        state.capture = stamp;
        return true;
    }
    if (state.capture?.ref !== row.ref || state.capture.dirty
        || state.capture.observer.takeRecords().length) return false;
    if (request.op === "observe" && request.inspectLinks === "verify") {
        state.capture.verified = true;
        return true;
    }
    return request.op === "navigate" && request.visual && state.capture.verified;
})
