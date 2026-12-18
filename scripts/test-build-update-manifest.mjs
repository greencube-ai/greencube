import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { spawnSync } from "node:child_process";
import test from "node:test";

test("builds one updater manifest for Windows and both Mac architectures", () => {
  const directory = mkdtempSync(join(tmpdir(), "greencube-release-manifest-"));
  try {
    const artifacts = {
      "windows-x86_64": "GreenCube_0.1.39_x64-setup.exe",
      "darwin-aarch64": "GreenCube_0.1.39_macos_aarch64.app.tar.gz",
      "darwin-x86_64": "GreenCube_0.1.39_macos_x64.app.tar.gz",
    };
    for (const [platform, filename] of Object.entries(artifacts)) {
      const artifact = join(directory, filename);
      writeFileSync(artifact, `${platform} payload`, "utf8");
      writeFileSync(`${artifact}.sig`, `${platform}-signature\n`, "utf8");
    }

    const output = join(directory, "latest.json");
    const argumentsList = [
      resolve("scripts/build-update-manifest.mjs"),
      "--version",
      "0.1.39",
      "--base-url",
      "https://models.greencube.app/downloads/0.1.39",
      "--output",
      output,
    ];
    for (const [platform, filename] of Object.entries(artifacts)) {
      argumentsList.push("--platform", `${platform}=${join(directory, filename)}`);
    }

    const result = spawnSync(process.execPath, argumentsList, {
      cwd: resolve("."),
      encoding: "utf8",
    });
    assert.equal(result.status, 0, result.stderr || result.stdout);

    const manifest = JSON.parse(readFileSync(output, "utf8"));
    assert.equal(manifest.version, "0.1.39");
    assert.deepEqual(Object.keys(manifest.platforms), Object.keys(artifacts));
    for (const [platform, filename] of Object.entries(artifacts)) {
      assert.equal(manifest.platforms[platform].signature, `${platform}-signature`);
      assert.equal(
        manifest.platforms[platform].url,
        `https://models.greencube.app/downloads/0.1.39/${filename}`,
      );
    }
  } finally {
    rmSync(directory, { recursive: true, force: true });
  }
});
