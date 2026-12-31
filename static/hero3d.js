import * as THREE from "/static/vendor/three.module.min.js";

const stage = document.getElementById("hero-3d-stage");
const canvas = document.getElementById("hero-3d-canvas");

if (stage && canvas) {
  initHero3D(stage, canvas);
}

function readThemeHex(name, fallback) {
  const val = getComputedStyle(document.documentElement)
    .getPropertyValue(name)
    .trim();
  return new THREE.Color(val || fallback);
}

function makeRadialDiscTexture(innerHex, midHex) {
  const size = 256;
  const c = document.createElement("canvas");
  c.width = size;
  c.height = size;
  const ctx = c.getContext("2d");
  const grad = ctx.createRadialGradient(
    size / 2,
    size / 2,
    4,
    size / 2,
    size / 2,
    size / 2
  );
  grad.addColorStop(0.0, `rgba(${Math.round(innerHex.r * 255)}, ${Math.round(innerHex.g * 255)}, ${Math.round(innerHex.b * 255)}, 0.48)`);
  grad.addColorStop(0.45, `rgba(${Math.round(midHex.r * 255)}, ${Math.round(midHex.g * 255)}, ${Math.round(midHex.b * 255)}, 0.18)`);
  grad.addColorStop(1.0, "rgba(0, 0, 0, 0)");
  ctx.fillStyle = grad;
  ctx.fillRect(0, 0, size, size);
  const tex = new THREE.CanvasTexture(c);
  tex.needsUpdate = true;
  return tex;
}

function makeSparkTexture() {
  const size = 64;
  const c = document.createElement("canvas");
  c.width = size;
  c.height = size;
  const ctx = c.getContext("2d");
  const grad = ctx.createRadialGradient(size / 2, size / 2, 1, size / 2, size / 2, size / 2);
  grad.addColorStop(0.0, "rgba(255, 255, 255, 1)");
  grad.addColorStop(0.35, "rgba(255, 230, 210, 0.7)");
  grad.addColorStop(1.0, "rgba(255, 255, 255, 0)");
  ctx.fillStyle = grad;
  ctx.fillRect(0, 0, size, size);
  const tex = new THREE.CanvasTexture(c);
  tex.needsUpdate = true;
  return tex;
}

function makeRuneArcTexture(accentHex, goldHex) {
  const size = 512;
  const c = document.createElement("canvas");
  c.width = size;
  c.height = size;
  const ctx = c.getContext("2d");
  const cx = size / 2;
  const cy = size / 2;

  ctx.clearRect(0, 0, size, size);
  const accRgb = `${Math.round(accentHex.r * 255)}, ${Math.round(accentHex.g * 255)}, ${Math.round(accentHex.b * 255)}`;
  const goldRgb = `${Math.round(goldHex.r * 255)}, ${Math.round(goldHex.g * 255)}, ${Math.round(goldHex.b * 255)}`;

  // Outer dashed arcane ring
  ctx.save();
  ctx.strokeStyle = `rgba(${accRgb}, 0.72)`;
  ctx.lineWidth = 3.5;
  ctx.setLineDash([28, 14, 10, 14]);
  ctx.beginPath();
  ctx.arc(cx, cy, 224, 0, Math.PI * 2);
  ctx.stroke();
  ctx.restore();

  // Mid segmented geometric arcs
  ctx.save();
  ctx.strokeStyle = `rgba(${goldRgb}, 0.65)`;
  ctx.lineWidth = 2.5;
  for (let i = 0; i < 4; i++) {
    const start = i * (Math.PI / 2) + 0.16;
    const end = start + Math.PI / 2 - 0.32;
    ctx.beginPath();
    ctx.arc(cx, cy, 192, start, end);
    ctx.stroke();
  }
  ctx.restore();

  // Crisp inner ring
  ctx.save();
  ctx.strokeStyle = `rgba(${accRgb}, 0.45)`;
  ctx.lineWidth = 2;
  ctx.beginPath();
  ctx.arc(cx, cy, 160, 0, Math.PI * 2);
  ctx.stroke();
  ctx.restore();

  const tex = new THREE.CanvasTexture(c);
  tex.needsUpdate = true;
  return tex;
}

function initHero3D(stageEl, canvasEl) {
  let renderer;
  try {
    renderer = new THREE.WebGLRenderer({
      canvas: canvasEl,
      alpha: true,
      antialias: true,
      powerPreference: "high-performance",
    });
  } catch {
    return;
  }

  renderer.setClearColor(0x000000, 0);
  renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));

  const accent = readThemeHex("--accent", "#e0465e");
  const gold = readThemeHex("--gold", "#e6ac4e");

  const scene = new THREE.Scene();
  const camera = new THREE.PerspectiveCamera(35, 16 / 10, 0.1, 30);
  camera.position.set(0, 0.04, 7.25);

  const rootGroup = new THREE.Group();
  rootGroup.position.set(0, 0.24, 0);
  scene.add(rootGroup);

  // 1. 3D Arcane Podium & Concentric Rotating Rings under boots
  const pedestalGroup = new THREE.Group();
  pedestalGroup.position.set(0, -1.42, 0.05);
  pedestalGroup.rotation.x = -Math.PI * 0.44;
  rootGroup.add(pedestalGroup);

  const floorGlowMat = new THREE.MeshBasicMaterial({
    map: makeRadialDiscTexture(accent, gold),
    transparent: true,
    opacity: 0.68,
    blending: THREE.AdditiveBlending,
    depthWrite: false,
    side: THREE.DoubleSide,
  });
  const floorGlow = new THREE.Mesh(new THREE.PlaneGeometry(4.5, 4.5), floorGlowMat);
  floorGlow.position.z = -0.02;
  pedestalGroup.add(floorGlow);

  const runePlaneMat = new THREE.MeshBasicMaterial({
    map: makeRuneArcTexture(accent, gold),
    transparent: true,
    opacity: 0.85,
    blending: THREE.AdditiveBlending,
    depthWrite: false,
    side: THREE.DoubleSide,
  });
  const runeDisc = new THREE.Mesh(new THREE.PlaneGeometry(3.85, 3.85), runePlaneMat);
  pedestalGroup.add(runeDisc);

  const innerRing = new THREE.Mesh(
    new THREE.TorusGeometry(1.56, 0.013, 12, 96),
    new THREE.MeshBasicMaterial({
      color: accent,
      transparent: true,
      opacity: 0.6,
      blending: THREE.AdditiveBlending,
      depthWrite: false,
    })
  );
  innerRing.position.z = 0.06;
  pedestalGroup.add(innerRing);

  const goldOrbitalRing = new THREE.Mesh(
    new THREE.TorusGeometry(1.88, 0.01, 10, 96),
    new THREE.MeshBasicMaterial({
      color: gold,
      transparent: true,
      opacity: 0.45,
      blending: THREE.AdditiveBlending,
      depthWrite: false,
    })
  );
  goldOrbitalRing.rotation.x = 0.08;
  goldOrbitalRing.position.z = 0.14;
  pedestalGroup.add(goldOrbitalRing);

  // 2. Hero 3D Relief Mesh
  const loader = new THREE.TextureLoader();
  let heroShaderMat = null;
  let heroMesh = null;

  Promise.all([
    loader.loadAsync("/static/showcase/hero_roster_cutout.png"),
    loader.loadAsync("/static/showcase/hero_roster_depth.png"),
  ])
    .then(([colorTex, depthTex]) => {
      colorTex.minFilter = THREE.LinearMipmapLinearFilter;
      colorTex.magFilter = THREE.LinearFilter;
      colorTex.anisotropy = Math.min(8, renderer.capabilities.getMaxAnisotropy());
      depthTex.minFilter = THREE.LinearFilter;
      depthTex.magFilter = THREE.LinearFilter;

      const heroH = 3.12;
      const aspect =
        colorTex.image && colorTex.image.width && colorTex.image.height
          ? colorTex.image.width / colorTex.image.height
          : 586 / 438;
      const heroW = heroH * aspect;
      const geo = new THREE.PlaneGeometry(heroW, heroH, 160, 120);

      heroShaderMat = new THREE.ShaderMaterial({
        transparent: true,
        depthWrite: true,
        side: THREE.DoubleSide,
        uniforms: {
          uMap: { value: colorTex },
          uDepth: { value: depthTex },
          uLight: { value: new THREE.Vector2(0.0, 0.25) },
          uAccent: { value: accent.clone() },
          uGold: { value: gold.clone() },
          uTime: { value: 0 },
        },
        vertexShader: `
          uniform sampler2D uDepth;
          varying vec2 vUv;
          varying float vDepth;
          void main() {
            vUv = uv;
            float d = texture2D(uDepth, uv).r;
            vDepth = d;
            vec3 pos = position;
            pos.z += (d - 0.36) * 0.62;
            gl_Position = projectionMatrix * modelViewMatrix * vec4(pos, 1.0);
          }
        `,
        fragmentShader: `
          uniform sampler2D uMap;
          uniform sampler2D uDepth;
          uniform vec2 uLight;
          uniform vec3 uAccent;
          uniform vec3 uGold;
          uniform float uTime;
          varying vec2 vUv;
          varying float vDepth;

          void main() {
            vec4 tex = texture2D(uMap, vUv);
            float bottomFade = smoothstep(0.0, 0.022, vUv.y);
            float alpha = tex.a * bottomFade;
            if (alpha < 0.03) discard;

            // Compute pseudo-3D surface normal from smooth depth relief
            float eps = 0.008;
            float dL = texture2D(uDepth, vUv - vec2(eps, 0.0)).r;
            float dR = texture2D(uDepth, vUv + vec2(eps, 0.0)).r;
            float dD = texture2D(uDepth, vUv - vec2(0.0, eps)).r;
            float dU = texture2D(uDepth, vUv + vec2(0.0, eps)).r;
            vec3 norm = normalize(vec3((dL - dR) * 3.2, (dD - dU) * 3.2, 1.0));

            vec3 lightDir = normalize(vec3(uLight.x * 0.85, uLight.y * 0.75 + 0.35, 1.0));
            float diff = clamp(dot(norm, lightDir) * 0.5 + 0.5, 0.78, 1.14);

            // Subtle interactive 3D rim light on edges facing cursor/pedestal
            float rim = pow(clamp(1.0 - max(norm.z, 0.0), 0.0, 1.0), 1.8) * 0.24;
            float bottomWarm = smoothstep(0.28, 0.0, vUv.y) * 0.14;
            vec3 col = tex.rgb * diff;
            col += mix(uAccent, uGold, 0.35) * rim;
            col += uAccent * bottomWarm;

            gl_FragColor = vec4(col, alpha);
          }
        `,
      });

      heroMesh = new THREE.Mesh(geo, heroShaderMat);
      heroMesh.position.set(-0.52, 0.1, 0);
      rootGroup.add(heroMesh);
      stageEl.classList.add("is-3d-ready");
    })
    .catch(() => {
      // Fallback stays visible automatically if texture load fails
    });

  // 3. 3D Floating Heroic Embers in Z-depth (orbiting in front & behind heroes)
  const sparkCount = 95;
  const sparkPos = new Float32Array(sparkCount * 3);
  const sparkCol = new Float32Array(sparkCount * 3);
  const sparkMeta = new Float32Array(sparkCount * 2); // speed, phase

  for (let i = 0; i < sparkCount; i++) {
    const i3 = i * 3;
    const angle = Math.random() * Math.PI * 2;
    const radius = 0.9 + Math.random() * 1.8;
    sparkPos[i3] = Math.cos(angle) * radius * 1.25;
    sparkPos[i3 + 1] = -1.45 + Math.random() * 3.1;
    sparkPos[i3 + 2] = Math.sin(angle) * radius * 0.75;
    sparkMeta[i * 2] = 0.28 + Math.random() * 0.55;
    sparkMeta[i * 2 + 1] = Math.random() * Math.PI * 2;

    const c = Math.random() > 0.42 ? accent : gold;
    sparkCol[i3] = c.r;
    sparkCol[i3 + 1] = c.g;
    sparkCol[i3 + 2] = c.b;
  }

  const sparkGeo = new THREE.BufferGeometry();
  sparkGeo.setAttribute("position", new THREE.BufferAttribute(sparkPos, 3));
  sparkGeo.setAttribute("color", new THREE.BufferAttribute(sparkCol, 3));

  const sparkMat = new THREE.PointsMaterial({
    size: 0.11,
    map: makeSparkTexture(),
    vertexColors: true,
    transparent: true,
    opacity: 0.85,
    blending: THREE.AdditiveBlending,
    depthWrite: false,
  });
  const sparks = new THREE.Points(sparkGeo, sparkMat);
  rootGroup.add(sparks);

  // Resize tracking (vital when switching tabs!)
  let width = 1;
  let height = 1;
  function updateSize() {
    const rect = stageEl.getBoundingClientRect();
    const w = Math.max(1, Math.round(rect.width));
    const h = Math.max(1, Math.round(rect.height));
    if (w !== width || h !== height) {
      width = w;
      height = h;
      camera.aspect = w / h;
      camera.updateProjectionMatrix();
      renderer.setSize(w, h, false);
    }
  }
  updateSize();

  if (typeof ResizeObserver !== "undefined") {
    const ro = new ResizeObserver(() => updateSize());
    ro.observe(stageEl);
  }
  window.addEventListener("resize", updateSize);

  // Smooth mouse interaction
  let targetMX = 0;
  let targetMY = 0;
  let curMX = 0;
  let curMY = 0;

  window.addEventListener("pointermove", (e) => {
    const rect = stageEl.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    const cx = rect.left + rect.width * 0.5;
    const cy = rect.top + rect.height * 0.5;
    targetMX = Math.max(-1, Math.min(1, (e.clientX - cx) / (rect.width * 0.65)));
    targetMY = Math.max(-1, Math.min(1, (e.clientY - cy) / (rect.height * 0.75)));
  });

  stageEl.addEventListener("pointerleave", () => {
    targetMX *= 0.25;
    targetMY *= 0.25;
  });

  const clock = new THREE.Clock();
  function animate() {
    requestAnimationFrame(animate);
    const dt = Math.min(clock.getDelta(), 0.05);
    const elapsed = clock.elapsedTime;

    curMX += (targetMX - curMX) * 0.07;
    curMY += (targetMY - curMY) * 0.07;

    // Gentle 3D camera orbit + idle levitation
    const idleYaw = Math.sin(elapsed * 0.72) * 0.055;
    const idlePitch = Math.cos(elapsed * 0.55) * 0.025;
    const idleFloat = Math.sin(elapsed * 1.15) * 0.042;

    rootGroup.rotation.y = curMX * 0.17 + idleYaw;
    rootGroup.rotation.x = curMY * 0.065 + idlePitch;
    if (heroMesh) {
      heroMesh.position.y = 0.1 + idleFloat;
    }
    if (heroShaderMat) {
      heroShaderMat.uniforms.uTime.value = elapsed;
      heroShaderMat.uniforms.uLight.value.set(curMX + Math.sin(elapsed * 0.7) * 0.25, -curMY + 0.2);
    }

    // Rotate 3D pedestal runes & orbital halo
    runeDisc.rotation.z -= dt * 0.22;
    goldOrbitalRing.rotation.z += dt * 0.34;
    sparks.rotation.y += dt * 0.08;

    const pAttr = sparkGeo.getAttribute("position");
    for (let i = 0; i < sparkCount; i++) {
      const spd = sparkMeta[i * 2];
      const ph = sparkMeta[i * 2 + 1];
      let y = pAttr.getY(i) + dt * spd;
      if (y > 1.75) y = -1.45;
      pAttr.setY(i, y);
      const xDrift = Math.sin(elapsed * 1.2 + ph) * dt * 0.12;
      pAttr.setX(i, pAttr.getX(i) + xDrift);
    }
    pAttr.needsUpdate = true;

    if (stageEl.offsetParent !== null) {
      renderer.render(scene, camera);
    }
  }

  animate();
}
