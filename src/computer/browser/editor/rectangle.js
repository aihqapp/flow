// Standalone browser drawing component. A host page loads this script,
// places a single SVG inside <vector-board>, and links a native radio
// toolbar to the SVG using aria-controls. Coordinates are SVG user units.
(() => {
    class VectorBoard extends HTMLElement {
        #drag = null;
        constructor() {
            super();
            for (const type of ["pointerdown","pointermove","pointerup","pointercancel","lostpointercapture"])
                this.addEventListener(type, event => this.#pointer(event));
        }
        disconnectedCallback() { this.#drag = null; }
        #tool(svg) {
            const bars = Array.from(document.querySelectorAll("[role=toolbar],[role=radiogroup]"))
                .filter(bar => bar.getAttribute("aria-controls") === svg.id);
            if (bars.length !== 1) return;
            const tools = bars[0].querySelectorAll('input[type=radio]:checked:enabled');
            if (tools.length === 1 && ["rectangle","ellipse"].includes(tools[0].value))
                return tools[0].value;
        }
        #pointer(event) {
            const {type,pointerId,isTrusted,clientX,clientY} = event;
            if (!event.isPrimary) return;
            const old = this.#drag;
            if (old && (old.pointerId !== pointerId || old.isTrusted !== isTrusted)) return;
            this.#drag = null;
            if (type === "pointercancel" || type === "lostpointercapture") return;
            const svg = this.firstElementChild;
            if (!(svg instanceof SVGSVGElement) || !svg.id || this.children.length !== 1
                || !svg.contains(event.target) || !svg.isConnected) return;
            const tool = this.#tool(svg), matrix = svg.getScreenCTM();
            if (!tool || !matrix) return;
            const point = new DOMPoint(clientX,clientY).matrixTransform(matrix.inverse());
            const {x,y} = point;
            if (![x,y].every(Number.isFinite)) return;
            if (type === "pointerdown") {
                if (old || event.button !== 0 || event.buttons !== 1) return;
                if (isTrusted) svg.setPointerCapture(pointerId);
                this.#drag = {pointerId,isTrusted,tool,svg,x,y};
            } else {
                if (!old || svg !== old.svg || tool !== old.tool) return;
                if (type === "pointermove" && event.buttons === 1) {
                    this.#drag = {...old,moved:true};
                } else if (type === "pointerup" && event.button === 0 && !event.buttons && old.moved) {
                    const width = Math.abs(x-old.x), height = Math.abs(y-old.y);
                    if (!width || !height) return;
                    const shape = document.createElementNS("http://www.w3.org/2000/svg",
                        tool === "rectangle" ? "rect" : "ellipse");
                    const bounds = tool === "rectangle"
                        ? {x:Math.min(x,old.x),y:Math.min(y,old.y),width,height}
                        : {cx:(x+old.x)/2,cy:(y+old.y)/2,rx:width/2,ry:height/2};
                    for (const [key,value] of Object.entries({...bounds,stroke:"black","stroke-width":2,fill:"none"}))
                        shape.setAttribute(key,String(value));
                    svg.appendChild(shape);
                } else return;
            }
            event.preventDefault();
        }
    }
    customElements.define("vector-board",VectorBoard);
})();
