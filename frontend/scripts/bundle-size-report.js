const fs = require('node:fs');
const path = require('node:path');
const zlib = require('node:zlib');

const frontendDir = path.resolve(__dirname, '..');
const buildDir = path.join(frontendDir, 'build');
const staticDir = path.join(buildDir, 'static');
const indexHtmlPath = path.join(buildDir, 'index.html');

function parseArgs(argv) {
  let jsonOut = null;
  for (let i = 0; i < argv.length; i++) {
    if (argv[i] === '--json' && argv[i + 1]) {
      jsonOut = argv[i + 1];
      i++;
    }
  }
  return { jsonOut };
}

function getReferencedCssFromHtml(html) {
  const refs = new Set();
  const linkRegex = /<link[^>]+href=["']([^"']+\.css)["']/gi;
  let match;
  while ((match = linkRegex.exec(html)) !== null) {
    refs.add(path.basename(match[1]));
  }
  return refs;
}

function isInitialLoadFile(fileName, referencedCss) {
  if (fileName.endsWith('.js')) {
    return (
      /^index-.*\.js$/.test(fileName) ||
      /^vendor-react-.*\.js$/.test(fileName) ||
      /^vendor-motion-.*\.js$/.test(fileName) ||
      /^vendor-icons-.*\.js$/.test(fileName)
    );
  }
  if (fileName.endsWith('.css')) {
    return referencedCss.has(fileName);
  }
  return false;
}

function main() {
  const { jsonOut } = parseArgs(process.argv.slice(2));
  if (!fs.existsSync(staticDir)) {
    console.error(`Build static directory not found: ${staticDir}`);
    process.exit(1);
  }

  const indexHtml = fs.existsSync(indexHtmlPath)
    ? fs.readFileSync(indexHtmlPath, 'utf8')
    : '';
  const referencedCss = getReferencedCssFromHtml(indexHtml);

  const entries = fs
    .readdirSync(staticDir)
    .filter((f) => f.endsWith('.js') || f.endsWith('.css'))
    .sort((a, b) => a.localeCompare(b));

  const files = entries.map((file) => {
    const buf = fs.readFileSync(path.join(staticDir, file));
    const gz = zlib.gzipSync(buf, { level: 9 });
    const type = file.endsWith('.js') ? 'js' : 'css';
    return {
      file,
      type,
      rawBytes: buf.length,
      gzipBytes: gz.length,
      rawKb: Number((buf.length / 1024).toFixed(2)),
      gzipKb: Number((gz.length / 1024).toFixed(2)),
      initialLoad: isInitialLoadFile(file, referencedCss),
    };
  });

  const sumBy = (list) => ({
    rawBytes: list.reduce((acc, item) => acc + item.rawBytes, 0),
    gzipBytes: list.reduce((acc, item) => acc + item.gzipBytes, 0),
    rawKb: Number((list.reduce((acc, item) => acc + item.rawBytes, 0) / 1024).toFixed(2)),
    gzipKb: Number((list.reduce((acc, item) => acc + item.gzipBytes, 0) / 1024).toFixed(2)),
  });

  const jsFiles = files.filter((f) => f.type === 'js');
  const cssFiles = files.filter((f) => f.type === 'css');
  const initialFiles = files.filter((f) => f.initialLoad);
  const vendorReact = jsFiles.find((f) => /^vendor-react-.*\.js$/.test(f.file)) || null;
  const entryIndex = jsFiles.find((f) => /^index-.*\.js$/.test(f.file)) || null;

  const report = {
    generatedAt: new Date().toISOString(),
    totals: {
      all: sumBy(files),
      js: sumBy(jsFiles),
      css: sumBy(cssFiles),
      initialLoad: sumBy(initialFiles),
      vendorReact: vendorReact ? { file: vendorReact.file, rawBytes: vendorReact.rawBytes, gzipBytes: vendorReact.gzipBytes, rawKb: vendorReact.rawKb, gzipKb: vendorReact.gzipKb } : null,
      entryIndex: entryIndex ? { file: entryIndex.file, rawBytes: entryIndex.rawBytes, gzipBytes: entryIndex.gzipBytes, rawKb: entryIndex.rawKb, gzipKb: entryIndex.gzipKb } : null,
    },
    initialLoadFiles: initialFiles.map((f) => f.file),
    files,
  };

  console.log('\n=== Bundle Size Report ===');
  for (const f of [...files].sort((a, b) => b.gzipBytes - a.gzipBytes)) {
    const tag = f.initialLoad ? '[INITIAL]' : '         ';
    console.log(`${tag} ${f.file.padEnd(42)} raw: ${f.rawKb.toFixed(2).padStart(7)} kB | gzip: ${f.gzipKb.toFixed(2).padStart(7)} kB`);
  }
  console.log('--- Summary ---');
  console.log(`Total JS     : ${report.totals.js.rawKb} kB raw | ${report.totals.js.gzipKb} kB gzip (${report.totals.js.gzipBytes} B)`);
  console.log(`Total CSS    : ${report.totals.css.rawKb} kB raw | ${report.totals.css.gzipKb} kB gzip (${report.totals.css.gzipBytes} B)`);
  console.log(`Initial Load : ${report.totals.initialLoad.rawKb} kB raw | ${report.totals.initialLoad.gzipKb} kB gzip (${report.totals.initialLoad.gzipBytes} B)`);
  if (vendorReact) {
    console.log(`vendor-react : ${vendorReact.rawKb} kB raw | ${vendorReact.gzipKb} kB gzip (${vendorReact.gzipBytes} B)`);
  }

  if (jsonOut) {
    const resolvedOut = path.isAbsolute(jsonOut) ? jsonOut : path.resolve(process.cwd(), jsonOut);
    fs.mkdirSync(path.dirname(resolvedOut), { recursive: true });
    fs.writeFileSync(resolvedOut, JSON.stringify(report, null, 2) + '\n', 'utf8');
    console.log(`Wrote JSON report to ${resolvedOut}`);
  }
}

main();
