// Page-owned bitmap editor. Load after a <raster-board> containing a
// single canvas. A native radio toolbar references its id via aria-controls.
// The bitmap is the document. There are no layers or automatic saves.
(() => {
    class RasterBoard extends HTMLElement {
        #canvas;
        #context;
        #gesture;
        connectedCallback() {
            if (this.#canvas) return;
            const canvas = this.firstElementChild;
            if (!(canvas instanceof HTMLCanvasElement) || !canvas.id || this.children.length !== 1
                || !canvas.width || !canvas.height || canvas.width*canvas.height > 1048576) return;
            const ctx = canvas.getContext("2d",{alpha:false,willReadFrequently:true});
            if (!ctx) return;
            this.#canvas = canvas;
            this.#context = ctx;
            ctx.fillStyle = "white";
            ctx.fillRect(0,0,canvas.width,canvas.height);
            for (const type of ["pointerdown","pointermove","pointerup","pointercancel","lostpointercapture"])
                canvas.addEventListener(type,e=>this.#handle(e));
        }
        disconnectedCallback() { this.#gesture = null; }
        #handle(e) {
            const {type,pointerId,isTrusted} = e;
            const start = this.#gesture;
            if (!e.isPrimary || start && (start.pointerId !== pointerId || start.isTrusted !== isTrusted)) return;
            this.#gesture = null;
            if (type === "pointercancel" || type === "lostpointercapture") return;
            const canvas = this.#canvas;
            if (e.target !== canvas || canvas.parentElement !== this || !canvas.isConnected) return;
            const groups = Array.from(document.querySelectorAll("[role=toolbar],[role=radiogroup]"))
                .filter(bar=>bar.getAttribute("aria-controls") === canvas.id);
            if (groups.length !== 1) return;
            const tools = groups[0].querySelectorAll("input[type=radio]:checked:enabled");
            if (tools.length !== 1 || tools[0].value !== "rectangle") return;
            const box = canvas.getBoundingClientRect();
            const x = Math.round((e.clientX-box.left)*canvas.width/box.width);
            const y = Math.round((e.clientY-box.top)*canvas.height/box.height);
            if (!(x >= 0 && y >= 0 && x < canvas.width && y < canvas.height)) return;
            if (type === "pointerdown" && !start && e.button === 0 && e.buttons === 1) {
                if (isTrusted) canvas.setPointerCapture(pointerId);
                this.#gesture = {pointerId,isTrusted,x,y,tool:tools[0]};
            } else if (start && start.tool === tools[0]) {
                if (type === "pointermove" && e.buttons === 1) {
                    this.#gesture = {...start,moved:true};
                } else if (type === "pointerup" && !e.buttons && e.button === 0 && start.moved
                    && x !== start.x && y !== start.y) {
                    this.#context.strokeRect(Math.min(start.x,x)+0.5,Math.min(start.y,y)+0.5,
                        Math.abs(x-start.x),Math.abs(y-start.y));
                } else return;
            } else return;
            e.preventDefault();
        }
    }
    customElements.define("raster-board",RasterBoard);
})();
