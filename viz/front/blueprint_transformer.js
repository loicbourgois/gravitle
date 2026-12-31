export function translateBlueprint(
  text,
  materials,
  linkRenderRatio = 0.7,
  particleRenderRatio = 1,
  linkSize = 10,
) {
  const normalized = text.replace(/\r\n?/g, "\n");
  const header = "[shape]\n";

  for (const [name, value] of [
    ["link_render_ratio", linkRenderRatio],
    ["particle_render_ratio", particleRenderRatio],
  ]) {
    if (!Number.isFinite(value) || value < 0) {
      throw new Error(`${name} must be finite and non-negative.`);
    }
  }

  if (!Number.isFinite(linkSize) || linkSize <= 0) {
    throw new Error("link_size must be finite and positive.");
  }

  if (!normalized.startsWith(header)) {
    throw new Error("Blueprint must start with [shape].");
  }

  const sections = normalized.slice(header.length).split("\n[size]\n");
  if (sections.length !== 2) {
    throw new Error("Blueprint must contain one [size] section.");
  }

  const shape = sections[0].split("\n");
  const sizes = sections[1].split("\n");
  const drawn = shape.map(line => Array(line.length).fill(" "));
  const expectedSizes = shape.map(line => [...line]);
  const materialIndexes = new Map(
    materials.map((material, index) => [material.symbol, index]),
  );
  const positions = new Map();
  const particles = [];
  const links = [];

  for (let row = 0; row < shape.length; row += 1) {
    const line = shape[row];

    for (let column = 0; column < line.length; column += 1) {
      const character = line[column];
      if (" -/\\".includes(character)) {
        continue;
      }

      const symbol = line.slice(column, column + 2);
      if (!/^[a-z]{2}$/.test(symbol) || !materialIndexes.has(symbol)) {
        throw new Error(
          `Unknown material at row ${row + 1}, column ${column + 1}.`,
        );
      }

      const sizeText = (sizes[row] ?? "").slice(column, column + 2);
      if (!/^\d{2}$/.test(sizeText) || Number(sizeText) === 0) {
        throw new Error(
          `Expected a positive two-digit size at row ${row + 1}, ` +
          `column ${column + 1}.`,
        );
      }

      particles.push({
        column,
        row,
        x: column * linkSize / 6,
        y: -row * linkSize * Math.sqrt(3) / 4,
        radius: Number(sizeText) / 2,
        material: materialIndexes.get(symbol),
      });

      drawn[row][column] = symbol[0];
      drawn[row][column + 1] = symbol[1];
      expectedSizes[row][column] = sizeText[0];
      expectedSizes[row][column + 1] = sizeText[1];
      column += 1;
    }
  }

  if (particles.length === 0) {
    throw new Error("Blueprint must contain at least one particle.");
  }

  particles.sort((a, b) => (
    (materials[a.material].render_order ?? -1) -
    (materials[b.material].render_order ?? -1)
  ));

  particles.forEach((particle, index) => {
    positions.set(`${particle.column},${particle.row}`, index);
  });

  const directions = [
    [6, 0, "----", 2, 0],
    [3, -2, "/", 2, -1],
    [3, 2, "\\", 2, 1],
  ];

  particles.forEach((particle, a) => {
    for (const [dx, dy, glyph, offsetX, offsetY] of directions) {
      const b = positions.get(
        `${particle.column + dx},${particle.row + dy}`,
      );
      if (b === undefined) {
        continue;
      }

      const row = particle.row + offsetY;
      const column = particle.column + offsetX;
      if (shape[row]?.slice(column, column + glyph.length) !== glyph) {
        continue;
      }

      links.push({ a, b });
      for (let index = 0; index < glyph.length; index += 1) {
        drawn[row][column + index] = glyph[index];
      }
    }
  });

  const rows = Math.max(shape.length, sizes.length);
  for (let row = 0; row < rows; row += 1) {
    const expected = expectedSizes[row]?.join("") ?? "";
    if (expected.trimEnd() !== (sizes[row] ?? "").trimEnd()) {
      throw new Error(`Shape and size layouts differ at row ${row + 1}.`);
    }

    const consumed = drawn[row]?.join("") ?? "";
    if (consumed.trimEnd() !== (shape[row] ?? "").trimEnd()) {
      throw new Error(`Invalid or dangling link at row ${row + 1}.`);
    }
  }

  let minX = Infinity;
  let maxX = -Infinity;
  let minY = Infinity;
  let maxY = -Infinity;

  for (const particle of particles) {
    // Include physical debug contours and the gradient field's support.
    const support = Math.max(
      particle.radius,
      particle.radius * particleRenderRatio * 2,
    );
    minX = Math.min(minX, particle.x - support);
    maxX = Math.max(maxX, particle.x + support);
    minY = Math.min(minY, particle.y - support);
    maxY = Math.max(maxY, particle.y + support);
  }

  for (const link of links) {
    const a = particles[link.a];
    const b = particles[link.b];
    // Disk radius is half the segment length times linkRenderRatio.
    const support = Math.hypot(b.x - a.x, b.y - a.y) * linkRenderRatio;
    const x = (a.x + b.x) / 2;
    const y = (a.y + b.y) / 2;

    minX = Math.min(minX, x - support);
    maxX = Math.max(maxX, x + support);
    minY = Math.min(minY, y - support);
    maxY = Math.max(maxY, y + support);
  }

  const centerX = (minX + maxX) / 2;
  const centerY = (minY + maxY) / 2;

  for (const particle of particles) {
    particle.x -= centerX;
    particle.y -= centerY;
  }

  return {
    particles,
    links,
    width: maxX - minX,
    height: maxY - minY,
  };
}