// Included only for explicitly requested browser form operations. The page
// never receives the draft. A disconnected live field invalidates the binding.
((state, outline, elements) => {
    if (document.querySelector("iframe,frame,object,embed")) return;
    const drafts = state.drafts ??= new WeakMap();
    const submitted = state.submitted ??= new Set();
    const receipts = state.receipts ??= new Set();
    const confirmed = state.confirmed ??= new WeakMap();
    const targets = new Map();
    // A reviewed POST is a separate explicit command. Require a real,
    // unambiguous one-value HTML form and constrain the actual browser request
    // independently. Never call page handlers, native submit or requestSubmit.
    const submission = field => {
        const form = field.form;
        if (!(form instanceof HTMLFormElement) || !form.isConnected
            || navigator.serviceWorker?.controller
            || form.getAttribute("method")?.toLowerCase() !== "post"
            || form.hasAttribute("target") || form.hasAttribute("is")
            || (form.getAttribute("accept-charset") || "utf-8").toLowerCase() !== "utf-8"
            || (form.getAttribute("enctype") || "application/x-www-form-urlencoded")
                .toLowerCase() !== "application/x-www-form-urlencoded"
            || !/^[a-zA-Z][a-zA-Z0-9_-]{0,63}$/.test(field.name)
            // Do not circumvent constraints or ask checkValidity(), which
            // can invoke page handlers. Hand ambiguous encodings to the user.
            || field.validity?.customError
            || ["dirname","formaction","formmethod","formtarget","formenctype","formnovalidate",
                "pattern","minlength","maxlength","wrap"].some(key => field.hasAttribute(key))
            || !form.getAttribute("action")
            || field.parentElement !== form && !form.contains(field)) return;
        const members = Object.getOwnPropertyDescriptor(HTMLFormElement.prototype,"elements").get.call(form);
        if (members.length !== 1 || members[0] !== field) return;
        const action = Object.getOwnPropertyDescriptor(HTMLFormElement.prototype,"action").get.call(form);
        const page = new URL(location.href);
        const url = new URL(action);
        if (url.protocol !== "https:" || url.origin !== page.origin || url.username || url.password
            || !/^\/[a-zA-Z0-9_.~/-]*$/.test(url.pathname)
            || action !== url.origin + url.pathname) return;
        return {action, parameter:field.name, destination:"POST " + action + " · " + field.name};
    };

    const receipt = async (response, post, value) => {
        if (![200,201].includes(response.status) || response.redirected
            || response.url !== post.action
            || response.headers.get("content-type")?.split(";")[0].trim().toLowerCase() !== "application/json"
            || !response.body) return false;
        const reader = response.body.getReader();
        const buffer = new Uint8Array(8192);
        let length = 0;
        try {
            for (;;) {
                const chunk = await reader.read();
                if (chunk.done) break;
                if (chunk.value.length > buffer.length - length) return false;
                buffer.set(chunk.value,length);
                length += chunk.value.length;
            }
        } finally { await reader.cancel(); }
        const data = JSON.parse(new TextDecoder("utf-8",{fatal:true}).decode(buffer.subarray(0,length)));
        if (!data || Object.keys(data).length !== 3
            || data.field !== post.parameter || data.value !== value
            || typeof data.receipt !== "string" || !/^[a-zA-Z0-9_-]{1,128}$/.test(data.receipt)
            || receipts.has(data.receipt)) return false;
        receipts.add(data.receipt);
        return true;
    };
    for (const row of outline.slice()) {
        const field = elements.get(row.ref);
        if (row.role !== "field" || !row.enabled || !row.hit || !row.name || !field?.isConnected
            || !(field instanceof HTMLInputElement && field.type === "text"
                || field instanceof HTMLTextAreaElement)
            || field.readOnly || field.value !== "" || field.hasAttribute("is")
            || field.hasAttribute("form") || field.hasAttribute("role")
            || field.autocomplete && field.autocomplete !== "off") continue;
        const draft = {...row,role:"draft",ref:"draft:"+row.ref,destination:""};
        const key = JSON.stringify(row);
        const old = drafts.get(field);
        if (old?.key === key) draft.value = old.value;
        outline.push(draft);
        targets.set(draft.ref, {field,key,row:draft});
        const post = submission(field);
        if (!post) continue;
        const send = {...row,role:"submission",ref:"submission:"+row.ref,
            parent:row.parent+"."+state.id(field.form),destination:post.destination};
        const binding = JSON.stringify(send);
        const ack = confirmed.get(field);
        outline.push(send);
        targets.set(send.ref,{field,row:send,post,binding});
        if (ack?.binding === binding)
            outline.push({...send,role:"confirmation",ref:"confirmation:"+row.ref,
                name:"POST receipt",value:ack.value,parent:send.ref,enabled:false});
    }
    return request => {
        const target = targets.get(request.ref);
        if (!target || request.op !== target.row.role || request.parent !== target.row.parent
            || request.destination !== target.row.destination || !target.field.isConnected
            || typeof request.value !== "string" || !request.value || request.value.length > 4096
            || /[\u0000-\u001f\u007f]/.test(request.value)) return false;
        if (request.op === "draft") {
            drafts.set(target.field, {key:target.key, value:request.value});
            return true;
        }
        const post = target.post;
        if (!post || submitted.has(post.action) || navigator.serviceWorker?.controller) return false;
        // Mark attempted before the first possible disclosure, even if the
        // response is lost. The browser enforces origin, credential and
        // redirect limits. A status code by itself is never a confirmation.
        submitted.add(post.action);
        return (async () => {
            try {
                const response = await fetch(post.action,{
                    method:"POST", mode:"same-origin", credentials:"omit", redirect:"error",
                    cache:"no-store", referrerPolicy:"no-referrer", signal:AbortSignal.timeout(1500),
                    body:new URLSearchParams([[post.parameter,request.value]])
                });
                if (await receipt(response, post, request.value)) {
                    confirmed.set(target.field,{binding:target.binding,value:request.value});
                    return true;
                }
            } catch { /* The request may have reached the recipient. */ }
            return {uncertain:true};
        })();
    };
})
