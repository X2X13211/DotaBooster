import * as THREE from "/static/vendor/three.module.min.js";

const canvas = document.getElementById("bg-canvas");

function readThemeColor(name, fallback) {
  const val = getComputedStyle(document.documentElement)
    .getPropertyValue(name)
    .trim();
  return new THREE.Color(val || fallback);
}

const bgColor = readThemeColor("--bg", "#131216");
const accentColor = readThemeColor("--accent", "#e0465e");
const goldColor = readThemeColor("--gold", "#e6ac4e");

const scene = new THREE.Scene();
scene.background = bgColor.clone();
scene.fog = new THREE.FogExp2(bgColor.getHex(), 0.055);

const camera = new THREE.PerspectiveCamera(
  45,
  window.innerWidth / window.innerHeight,
  0.1,
  100
);
camera.position.set(0, 0.2, 8.2);

const renderer = new THREE.WebGLRenderer({
  canvas,
  antialias: true,
  powerPreference: "high-performance",
});
renderer.setSize(window.innerWidth, window.innerHeight);
renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));

const particleCount = 150;
const positions = new Float32Array(particleCount * 3);
const colors = new Float32Array(particleCount * 3);
const speeds = new Float32Array(particleCount);

for (let i = 0; i < particleCount; i++) {
  const i3 = i * 3;
  positions[i3] = (Math.random() - 0.5) * 16;
  positions[i3 + 1] = (Math.random() - 0.5) * 11;
  positions[i3 + 2] = (Math.random() - 0.5) * 9 - 1.0;
  speeds[i] = 0.22 + Math.random() * 0.48;

  const mix = Math.random() > 0.72 ? goldColor : accentColor;
  colors[i3] = mix.r;
  colors[i3 + 1] = mix.g;
  colors[i3 + 2] = mix.b;
}

const particlesGeo = new THREE.BufferGeometry();
particlesGeo.setAttribute("position", new THREE.BufferAttribute(positions, 3));
particlesGeo.setAttribute("color", new THREE.BufferAttribute(colors, 3));

const particlesMat = new THREE.PointsMaterial({
  size: 0.055,
  vertexColors: true,
  transparent: true,
  opacity: 0.7,
  blending: THREE.AdditiveBlending,
  depthWrite: false,
});
const particles = new THREE.Points(particlesGeo, particlesMat);
scene.add(particles);

let targetX = 0;
let targetY = 0;
let pulseBoost = 0;

window.addEventListener("pointermove", (e) => {
  targetX = (e.clientX / window.innerWidth - 0.5) * 0.35;
  targetY = (e.clientY / window.innerHeight - 0.5) * 0.22;
});

window.addEventListener("resize", () => {
  camera.aspect = window.innerWidth / window.innerHeight;
  camera.updateProjectionMatrix();
  renderer.setSize(window.innerWidth, window.innerHeight);
  renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
});

window.__triggerSceneSuccessPulse = () => {
  pulseBoost = 1.0;
};

const clock = new THREE.Clock();

function animate() {
  requestAnimationFrame(animate);
  const dt = Math.min(clock.getDelta(), 0.05);

  pulseBoost = Math.max(0, pulseBoost - dt * 0.85);
  particlesMat.opacity = 0.7 + pulseBoost * 0.25;

  const posAttr = particlesGeo.getAttribute("position");
  for (let i = 0; i < particleCount; i++) {
    let y = posAttr.getY(i) + dt * speeds[i] * (1 + pulseBoost * 1.4);
    if (y > 5.6) y = -5.6;
    posAttr.setY(i, y);
  }
  posAttr.needsUpdate = true;

  particles.rotation.y += (targetX - particles.rotation.y) * 0.04;
  particles.rotation.x += (targetY - particles.rotation.x) * 0.04;

  renderer.render(scene, camera);
}

animate();
