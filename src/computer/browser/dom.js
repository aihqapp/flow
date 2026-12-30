// Runs in an isolated world. Dispatch repeats the snapshot in one JS turn.
((request, plan, forms, clip, vector) => {
    const state = globalThis.__flow ??= { ids: new WeakMap(), next: 0 };
    const controls = [];
    const outline = [];
    const clean = s => String(s || "").replace(/\s+/g, " ").trim();
    const visible = el => el.getClientRects().length && el.checkVisibility({checkOpacity:true, checkVisibilityCSS:true});
    const submitter = el => (el instanceof HTMLButtonElement || el instanceof HTMLInputElement) && el.type === "submit";
    const destination = el => {
        if (!(el.form instanceof HTMLFormElement)) return "";
        if (submitter(el) && el.hasAttribute("formaction")) return el.formAction;
        // A field named "action" can shadow form.action.
        return Object.getOwnPropertyDescriptor(HTMLFormElement.prototype, "action").get.call(el.form);
    };
    // innerText can include textarea defaults and nested contenteditable drafts.
    // Walk rendered text outside editing hosts without changing the live page.
    const publicText = root => {
        if (!root || root.isContentEditable) return "";
        const walker = document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT, {
            acceptNode(node) {
                if (node.nodeType === Node.TEXT_NODE)
                    return node.data.trim() && visible(node.parentElement) ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_SKIP;
                return node.isContentEditable || node.matches("textarea,input,select,script,style,noscript")
                    ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_SKIP;
            }
        });
        const parts = [];
        while (walker.nextNode()) parts.push(walker.currentNode.data);
        return parts.join("\n");
    };
    if (!document.body || document.readyState === "loading") return {loading:true};
    if (document.querySelector('input[type=password],input[autocomplete^="cc-"],input[autocomplete="one-time-code"]'))
        return {blocked:true};
    const fields = 'a[href],button,input,textarea,select,[role=button],[role=tab],[role=link],[contenteditable=true]';
    const extra = plan ? ',[role=switch],[role=checkbox],[role=radio]' : '';
    for (const el of document.querySelectorAll(fields + extra)) {
        if (!visible(el) || el.closest('[inert],[aria-hidden=true]')) continue;
        if (el instanceof HTMLInputElement && !["button","submit","reset","radio","checkbox","text","search","email","url","number","tel"].includes(el.type)) continue;
        if (!(el instanceof HTMLElement)) continue;
        const kind = el.isContentEditable ? "editable" : el.localName;
        const name = clean(el.getAttribute("aria-label") || publicText(el.labels?.[0]) ||
            ((["a","button"].includes(kind) || el.hasAttribute("role")) && publicText(el)) || el.placeholder || el.title ||
            el.name || (["submit","button"].includes(el.type) && el.value) || el.id);
        const editable = !el.readOnly && (kind === "textarea" || kind === "editable" || (kind === "input" && ["text","search","email","url","number","tel"].includes(el.type)));
        if ((editable || kind === "select") &&
            /password|passcode|passphrase|security code|card number|credit card|verification code|one.time.code|api.key|access.token|secret|\b(otp|pin|cvv|cvc)\b/i.test(
                [name, el.id, el.name, el.autocomplete].join(" "))) return {blocked:true};
        const value = kind === "editable" ? el.innerText : editable || kind === "select" ? el.value : "";
        if (!state.ids.has(el)) state.ids.set(el, ++state.next);
        if (controls.length >= 500 || name.length > 1024 || value.length > 4096 || (kind === "select" && el.options.length > 500))
            return {oversize:true};
        controls.push(el);
        outline.push({
            ref: "#" + state.ids.get(el), name, kind, type:el.type || "",
            enabled: !el.matches(":disabled,[aria-disabled=true]"), editable, value,
            checked:el.checked, href:kind === "a" ? el.href : "",
            form:destination(el), submitter:submitter(el),
            options:kind === "select" && !el.multiple ? Array.from(el.options, o => ({label:o.label,value:o.value,disabled:o.matches(":disabled")})) : []
        });
    }
    // Send only complete fields for privacy checks. The Rust adapter applies
    // the display limits after inspection, before any text reaches a planner.
    const text = publicText(document.body);
    const snap = {url:location.href, title:document.title, visible:!document.hidden,
        text, selection:plan ? "" : String(getSelection()),
        tables:plan ? "" : Array.from(document.querySelectorAll("table")).filter(visible).map(publicText).join("\n\n"),
        outline, scroll:scrollY};
    // Protocol 2 never enters the unrestricted legacy action vocabulary.
    if (plan) return plan(request, snap, controls, {clean, visible, publicText, forms, clip, vector});
    if (!request) {
        state.last = JSON.stringify(snap);
        return snap;
    }
    if (state.last !== JSON.stringify(snap) || !snap.visible) return false;
    state.last = null;
    const el = controls[outline.findIndex(c => c.ref === request.ref)];
    switch (request.op) {
        case "scroll": scrollTo({top:request.y, behavior:"instant"}); break;
        case "click": el.click(); break;
        case "fill":
            if (el.isContentEditable) el.innerText = request.value;
            else el.value = request.value;
            el.dispatchEvent(new Event("input", {bubbles:true}));
            el.dispatchEvent(new Event("change", {bubbles:true}));
            break;
        case "submit":
            if (destination(el) !== request.url || submitter(el) !== request.submitter) return false;
            HTMLFormElement.prototype.requestSubmit.call(el.form, request.submitter ? el : undefined);
            break;
        default: return false;
    }
    return true;
})
