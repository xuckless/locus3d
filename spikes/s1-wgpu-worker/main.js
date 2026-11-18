// Main thread: creates the canvas, transfers it to the worker, makes no WebGPU calls.
const canvas = document.getElementById("canvas");
const offscreen = canvas.transferControlToOffscreen();
const worker = new Worker("worker.js");
worker.onmessage = (e) => { document.body.dataset.worker = e.data; console.log("worker:", e.data); };
worker.onerror = (e) => { document.body.dataset.worker = "error: " + e.message; console.error("worker error:", e.message); };
worker.postMessage({ canvas: offscreen }, [offscreen]);
