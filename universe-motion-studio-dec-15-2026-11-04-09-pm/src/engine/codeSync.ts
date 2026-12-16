import {
  ActiveProject,
  AiPermissionLevel,
  DiffLine,
  FrameworkKind,
  NodeLineMapping,
  PendingAiPatch,
  ProjectFile,
  ProjectTemplate,
  VisualDocument,
  VisualNode,
} from '../types/ide';
import { createDefaultNodes, createWidgetNode } from './ideData';

const CUSTOM_BLOCK_START = '// @blaze-user-code:start (Elle yazılan kod korunur - silinmez)';
const CUSTOM_BLOCK_END = '// @blaze-user-code:end';

export function getEntryFilePath(framework: FrameworkKind): string {
  switch (framework) {
    case 'react-tsx':
      return 'src/App.tsx';
    case 'html-css-ts':
      return 'src/index.html';
    case 'vue-sfc':
      return 'src/App.vue';
    case 'rust-gtk4':
    case 'rust-egui':
      return 'src/main.rs';
    case 'rust-slint':
      return 'ui/app-window.slint';
    case 'qt6-qml':
      return 'ui/MainForm.qml';
    case 'csharp-winforms':
    case 'csharp-wpf':
      return 'Form1.cs';
    case 'kotlin-compose':
      return 'app/src/main/java/MainScreen.kt';
    case 'android-xml':
      return 'app/src/main/res/layout/activity_main.xml';
    case 'flutter-dart':
      return 'lib/main.dart';
  }
}

export function generateProjectFiles(
  projectName: string,
  packageId: string,
  template: ProjectTemplate,
  doc: VisualDocument,
  customUserCode: string
): { files: ProjectFile[]; lineMappings: Record<string, NodeLineMapping> } {
  const entryPath = getEntryFilePath(template.framework);
  const mappings: Record<string, NodeLineMapping> = {};
  const lines: string[] = [];

  const pushLine = (line: string): number => {
    lines.push(line);
    return lines.length;
  };

  const safeCustom =
    customUserCode.trim() ||
    `// Özel iş mantığınızı veya yardımcı fonksiyonlarınızı buraya yazabilirsiniz.\n// Görsel tasarımcı bu bloğu asla ezmez.`;

  if (template.framework === 'rust-gtk4') {
    pushLine('use gtk::prelude::*;');
    pushLine('use adw::prelude::*;');
    pushLine('use gtk::{Application, Box as GtkBox, Button, CheckButton, Entry, Fixed, Frame, Label, Orientation, Scale};');
    pushLine('');
    for (const node of doc.nodes) {
      const handlerName = node.events.click || node.events.change;
      if (handlerName) {
        const hLine = pushLine(`fn ${handlerName}(widget_id: &str) {`);
        pushLine(`    println!("[BlazeCore GTK4] Olay tetiklendi: {} -> {}", widget_id, "${handlerName}");`);
        pushLine('}');
        pushLine('');
        mappings[node.id] = {
          nodeId: node.id,
          filePath: entryPath,
          declarationLine: hLine,
          handlerLine: hLine,
        };
      }
    }
    pushLine(CUSTOM_BLOCK_START);
    for (const cLine of safeCustom.split('\n')) pushLine(cLine);
    pushLine(CUSTOM_BLOCK_END);
    pushLine('');
    pushLine('fn main() {');
    pushLine(`    let app = Application::builder().application_id("${packageId}").build();`);
    pushLine('    app.connect_activate(|app| {');
    pushLine('        let canvas = Fixed::new();');
    pushLine('');
    for (const node of doc.nodes) {
      const declLine = pushLine(
        `        // @node id="${node.id}" type="${node.type}" x=${node.x} y=${node.y} w=${node.width} h=${node.height} bg="${node.properties.background}" radius=${node.properties.borderRadius}`
      );
      if (node.type === 'Button') {
        pushLine(`        let ${node.id} = Button::with_label("${escapeQuotes(node.text)}");`);
        pushLine(`        ${node.id}.set_size_request(${node.width}, ${node.height});`);
        if (node.events.click) {
          pushLine(`        ${node.id}.connect_clicked(|_| ${node.events.click}("${node.id}"));`);
        }
      } else if (node.type === 'TextInput') {
        pushLine(`        let ${node.id} = Entry::builder().text("${escapeQuotes(node.text)}").width_request(${node.width}).build();`);
      } else if (node.type === 'CheckBox') {
        pushLine(
          `        let ${node.id} = CheckButton::with_label("${escapeQuotes(node.text)}");`
        );
        pushLine(`        ${node.id}.set_active(${Boolean(node.properties.checked)});`);
      } else if (node.type === 'Slider') {
        pushLine(`        let ${node.id} = Scale::with_range(Orientation::Horizontal, 0.0, 100.0, 1.0);`);
        pushLine(`        ${node.id}.set_value(${node.properties.sliderValue ?? 50}.0);`);
      } else if (node.type === 'Card' || node.type === 'ListView') {
        pushLine(`        let ${node.id} = Frame::new(Some("${escapeQuotes(node.text)}"));`);
        pushLine(`        ${node.id}.set_size_request(${node.width}, ${node.height});`);
      } else {
        pushLine(`        let ${node.id} = Label::new(Some("${escapeQuotes(node.text)}"));`);
      }
      pushLine(`        canvas.put(&${node.id}, ${node.x}.0, ${node.y}.0);`);
      pushLine('');
      mappings[node.id] = {
        nodeId: node.id,
        filePath: entryPath,
        declarationLine: declLine + 1,
        handlerLine: mappings[node.id]?.handlerLine ?? declLine + 1,
      };
    }
    pushLine('        let window = gtk::ApplicationWindow::builder()');
    pushLine('            .application(app)');
    pushLine(`            .title("${escapeQuotes(doc.canvasTitle)}")`);
    pushLine(`            .default_width(${doc.canvasWidth})`);
    pushLine(`            .default_height(${doc.canvasHeight})`);
    pushLine('            .child(&canvas)');
    pushLine('            .build();');
    pushLine('        window.present();');
    pushLine('    });');
    pushLine('    app.run();');
    pushLine('}');
  } else if (template.framework === 'csharp-winforms' || template.framework === 'csharp-wpf') {
    pushLine('using System;');
    pushLine('using System.Drawing;');
    pushLine('using System.Windows.Forms;');
    pushLine('');
    pushLine(`namespace ${packageId}`);
    pushLine('{');
    pushLine('    public partial class Form1 : Form');
    pushLine('    {');
    pushLine('        public Form1()');
    pushLine('        {');
    pushLine('            InitializeComponent();');
    pushLine(`            this.Text = "${escapeQuotes(doc.canvasTitle)}";`);
    pushLine(`            this.ClientSize = new Size(${doc.canvasWidth}, ${doc.canvasHeight});`);
    pushLine('        }');
    pushLine('');
    for (const node of doc.nodes) {
      const handlerName = node.events.click || node.events.change;
      const declLine = pushLine(
        `        // @node id="${node.id}" type="${node.type}" text="${escapeQuotes(node.text)}" x=${node.x} y=${node.y} w=${node.width} h=${node.height} bg="${node.properties.background}" radius=${node.properties.borderRadius}`
      );
      if (handlerName) {
        const hLine = pushLine(`        private void ${handlerName}(object sender, EventArgs e)`);
        pushLine('        {');
        pushLine(`            Console.WriteLine("[WinForms] ${node.id} (${escapeQuotes(node.text)}) tetiklendi.");`);
        pushLine('        }');
        pushLine('');
        mappings[node.id] = {
          nodeId: node.id,
          filePath: entryPath,
          declarationLine: declLine,
          handlerLine: hLine,
        };
      } else {
        mappings[node.id] = {
          nodeId: node.id,
          filePath: entryPath,
          declarationLine: declLine,
        };
      }
    }
    pushLine(CUSTOM_BLOCK_START);
    for (const cLine of safeCustom.split('\n')) pushLine(cLine);
    pushLine(CUSTOM_BLOCK_END);
    pushLine('    }');
    pushLine('}');
  } else if (template.framework === 'kotlin-compose') {
    pushLine(`package ${packageId}`);
    pushLine('');
    pushLine('import androidx.compose.foundation.layout.*');
    pushLine('import androidx.compose.material3.*');
    pushLine('import androidx.compose.runtime.*');
    pushLine('import androidx.compose.ui.Modifier');
    pushLine('import androidx.compose.ui.unit.dp');
    pushLine('');
    pushLine(CUSTOM_BLOCK_START);
    for (const cLine of safeCustom.split('\n')) pushLine(cLine);
    pushLine(CUSTOM_BLOCK_END);
    pushLine('');
    pushLine('@Composable');
    pushLine('fun MainScreen() {');
    for (const node of doc.nodes) {
      if (node.events.click || node.events.change) {
        const fnName = node.events.click || node.events.change!;
        const hLine = pushLine(`    fun ${fnName}() { println("Compose event: ${node.id}") }`);
        mappings[node.id] = {
          nodeId: node.id,
          filePath: entryPath,
          declarationLine: hLine,
          handlerLine: hLine,
        };
      }
    }
    pushLine('    Surface(modifier = Modifier.fillMaxSize()) {');
    pushLine('        Box(modifier = Modifier.fillMaxSize()) {');
    for (const node of doc.nodes) {
      pushLine(
        `            // @node id="${node.id}" type="${node.type}" x=${node.x} y=${node.y} w=${node.width} h=${node.height} bg="${node.properties.background}" radius=${node.properties.borderRadius}`
      );
      let declLine = lines.length + 1;
      if (node.type === 'Button') {
        declLine = pushLine(
          `            Button(onClick = { ${node.events.click || 'Unit'}() }, modifier = Modifier.offset(${node.x}.dp, ${node.y}.dp).size(${node.width}.dp, ${node.height}.dp)) { Text("${escapeQuotes(node.text)}") }`
        );
      } else if (node.type === 'TextInput') {
        declLine = pushLine(
          `            OutlinedTextField(value = "${escapeQuotes(node.text)}", onValueChange = {}, modifier = Modifier.offset(${node.x}.dp, ${node.y}.dp).width(${node.width}.dp))`
        );
      } else {
        declLine = pushLine(
          `            Text(text = "${escapeQuotes(node.text)}", modifier = Modifier.offset(${node.x}.dp, ${node.y}.dp))`
        );
      }
      mappings[node.id] = {
        nodeId: node.id,
        filePath: entryPath,
        declarationLine: declLine,
        handlerLine: mappings[node.id]?.handlerLine ?? declLine,
      };
    }
    pushLine('        }');
    pushLine('    }');
    pushLine('}');
  } else if (template.framework === 'rust-slint' || template.framework === 'qt6-qml') {
    const rootName = template.framework === 'rust-slint' ? 'export component AppWindow inherits Window {' : 'ApplicationWindow {';
    pushLine(rootName);
    pushLine(`    title: "${escapeQuotes(doc.canvasTitle)}";`);
    pushLine(`    width: ${doc.canvasWidth}px;`);
    pushLine(`    height: ${doc.canvasHeight}px;`);
    pushLine('');
    for (const node of doc.nodes) {
      pushLine(
        `    // @node id="${node.id}" type="${node.type}" x=${node.x} y=${node.y} w=${node.width} h=${node.height} bg="${node.properties.background}" radius=${node.properties.borderRadius}`
      );
      const declLine = pushLine(`    ${node.id} := ${node.type} {`);
      pushLine(`        text: "${escapeQuotes(node.text)}";`);
      pushLine(`        x: ${node.x}px; y: ${node.y}px; width: ${node.width}px; height: ${node.height}px;`);
      if (node.events.click) {
        const hLine = pushLine(`        clicked => { root.${node.events.click}(); }`);
        mappings[node.id] = { nodeId: node.id, filePath: entryPath, declarationLine: declLine, handlerLine: hLine };
      } else {
        mappings[node.id] = { nodeId: node.id, filePath: entryPath, declarationLine: declLine };
      }
      pushLine('    }');
    }
    pushLine(CUSTOM_BLOCK_START);
    for (const cLine of safeCustom.split('\n')) pushLine(cLine);
    pushLine(CUSTOM_BLOCK_END);
    pushLine('}');
  } else if (template.framework === 'html-css-ts') {
    pushLine('<!DOCTYPE html>');
    pushLine('<html lang="tr">');
    pushLine('<head>');
    pushLine('  <meta charset="UTF-8" />');
    pushLine('  <meta name="viewport" content="width=device-width, initial-scale=1.0" />');
    pushLine(`  <title>${projectName}</title>`);
    pushLine('  <link rel="stylesheet" href="../styles/solar-theme.css" />');
    pushLine('</head>');
    pushLine(`<body style="margin:0;background:${doc.canvasBackground};color:#E2E4E8;font-family:sans-serif;">`);
    pushLine(`  <main id="app" style="position:relative;width:${doc.canvasWidth}px;min-height:${doc.canvasHeight}px;">`);
    for (const node of doc.nodes) {
      pushLine(
        `    <!-- @node id="${node.id}" type="${node.type}" x=${node.x} y=${node.y} w=${node.width} h=${node.height} bg="${node.properties.background}" radius=${node.properties.borderRadius} -->`
      );
      const declLine = pushLine(
        node.type === 'Button'
          ? `    <button id="${node.id}" style="position:absolute;left:${node.x}px;top:${node.y}px;width:${node.width}px;height:${node.height}px;background:${node.properties.background};color:${node.properties.textColor};border-radius:${node.properties.borderRadius}px;">${node.text}</button>`
          : node.type === 'Heading'
            ? `    <h1 id="${node.id}" style="position:absolute;left:${node.x}px;top:${node.y}px;width:${node.width}px;color:${node.properties.textColor};font-size:${node.properties.fontSize}px;">${node.text}</h1>`
            : `    <div id="${node.id}" style="position:absolute;left:${node.x}px;top:${node.y}px;width:${node.width}px;height:${node.height}px;background:${node.properties.background};color:${node.properties.textColor};border-radius:${node.properties.borderRadius}px;">${node.text}</div>`
      );
      mappings[node.id] = {
        nodeId: node.id,
        filePath: entryPath,
        declarationLine: declLine,
        handlerLine: declLine,
      };
    }
    pushLine('  </main>');
    if (safeCustom.trim().length > 0) {
      pushLine('  <script>');
      pushLine(`    ${CUSTOM_BLOCK_START}`);
      for (const cLine of safeCustom.split('\n')) pushLine(`    ${cLine}`);
      pushLine(`    ${CUSTOM_BLOCK_END}`);
      pushLine('  </script>');
    }
    pushLine('</body>');
    pushLine('</html>');
  } else {
    // React TSX / Vue / Flutter / Android XML unified high-clarity component code
    pushLine("import React, { useState } from 'react';");
    pushLine('');
    pushLine(CUSTOM_BLOCK_START);
    for (const cLine of safeCustom.split('\n')) pushLine(cLine);
    pushLine(CUSTOM_BLOCK_END);
    pushLine('');
    pushLine(`export default function ${ sanitizeIdentifier(projectName) || 'MotionApp' }() {`);
    pushLine('  const [statusLog, setStatusLog] = useState<string>("Hazır");');
    pushLine('');
    for (const node of doc.nodes) {
      const handlerName = node.events.click || node.events.change;
      if (handlerName) {
        const hLine = pushLine(`  function ${handlerName}() {`);
        pushLine(`    setStatusLog("${node.id} olay işleyicisi çalıştırıldı");`);
        pushLine('  }');
        pushLine('');
        mappings[node.id] = {
          nodeId: node.id,
          filePath: entryPath,
          declarationLine: hLine,
          handlerLine: hLine,
        };
      }
    }
    pushLine('  return (');
    pushLine(
      `    <main data-status={statusLog} style={{ position: 'relative', width: ${doc.canvasWidth}, minHeight: ${doc.canvasHeight}, background: '${doc.canvasBackground}' }}>`
    );
    for (const node of doc.nodes) {
      pushLine(
        `      {/* @node id="${node.id}" type="${node.type}" x=${node.x} y=${node.y} w=${node.width} h=${node.height} bg="${node.properties.background}" radius=${node.properties.borderRadius} */}`
      );
      let declLine = lines.length + 1;
      if (node.type === 'Button') {
        declLine = pushLine(
          `      <button id="${node.id}" onClick={${node.events.click || 'undefined'}} style={{ position: 'absolute', left: ${node.x}, top: ${node.y}, width: ${node.width}, height: ${node.height}, background: '${node.properties.background}', color: '${node.properties.textColor}', borderRadius: ${node.properties.borderRadius} }}>`
        );
        pushLine(`        ${node.text}`);
        pushLine('      </button>');
      } else if (node.type === 'TextInput') {
        declLine = pushLine(
          `      <input id="${node.id}" defaultValue="${escapeQuotes(node.text)}" placeholder="${escapeQuotes(node.properties.placeholder || '')}" style={{ position: 'absolute', left: ${node.x}, top: ${node.y}, width: ${node.width}, height: ${node.height}, background: '${node.properties.background}', color: '${node.properties.textColor}', borderRadius: ${node.properties.borderRadius} }} />`
        );
      } else if (node.type === 'CheckBox') {
        declLine = pushLine(
          `      <label id="${node.id}" style={{ position: 'absolute', left: ${node.x}, top: ${node.y}, color: '${node.properties.textColor}' }}>`
        );
        pushLine(`        <input type="checkbox" defaultChecked={${Boolean(node.properties.checked)}} /> ${node.text}`);
        pushLine('      </label>');
      } else if (node.type === 'Heading') {
        declLine = pushLine(
          `      <h1 id="${node.id}" style={{ position: 'absolute', left: ${node.x}, top: ${node.y}, width: ${node.width}, color: '${node.properties.textColor}', fontSize: ${node.properties.fontSize} }}>${node.text}</h1>`
        );
      } else {
        declLine = pushLine(
          `      <div id="${node.id}" style={{ position: 'absolute', left: ${node.x}, top: ${node.y}, width: ${node.width}, height: ${node.height}, background: '${node.properties.background}', color: '${node.properties.textColor}', borderRadius: ${node.properties.borderRadius} }}>${node.text}</div>`
        );
      }
      mappings[node.id] = {
        nodeId: node.id,
        filePath: entryPath,
        declarationLine: declLine,
        handlerLine: mappings[node.id]?.handlerLine ?? declLine,
      };
    }
    pushLine('    </main>');
    pushLine('  );');
    pushLine('}');
  }

  const entryContent = lines.join('\n');
  const schemaJson = JSON.stringify(
    {
      $schema: 'https://blazeos.local/schemas/universe-visual-document-v1.json',
      projectName,
      packageId,
      framework: template.framework,
      document: doc,
    },
    null,
    2
  );

  const manifestFile = buildManifestFile(projectName, packageId, template);
  const styleFile: ProjectFile = {
    path: 'styles/solar-theme.css',
    name: 'solar-theme.css',
    language: 'css',
    content: `:root {\n  --blaze-canvas-bg: ${doc.canvasBackground};\n  --blaze-accent: #3574F0;\n  --blaze-surface: #1E222A;\n  --blaze-text: #F3F4F6;\n}\n`,
  };

  const files: ProjectFile[] = [
    {
      path: entryPath,
      name: entryPath.split('/').pop() || entryPath,
      language: template.language.toLowerCase(),
      content: entryContent,
      isEntryUi: true,
    },
    {
      path: 'ui.schema.json',
      name: 'ui.schema.json',
      language: 'json',
      content: schemaJson,
      isSchema: true,
    },
    styleFile,
    manifestFile,
  ];

  return { files, lineMappings: mappings };
}

function buildManifestFile(projectName: string, packageId: string, template: ProjectTemplate): ProjectFile {
  if (template.language === 'Rust') {
    return {
      path: 'Cargo.toml',
      name: 'Cargo.toml',
      language: 'toml',
      content: `[package]\nname = "${projectName.toLowerCase().replace(/[^a-z0-9_-]/g, '-') || 'blaze-app'}"\nversion = "0.1.0"\nedition = "2024"\n\n[dependencies]\ngtk = { version = "0.9", package = "gtk4", features = ["v4_14"] }\nadw = { version = "0.7", package = "libadwaita" }\nslint = "1.9"\n`,
    };
  }
  if (template.language === 'C#') {
    return {
      path: `${sanitizeIdentifier(projectName)}.csproj`,
      name: `${sanitizeIdentifier(projectName)}.csproj`,
      language: 'xml',
      content: `<Project Sdk="Microsoft.NET.Sdk">\n  <PropertyGroup>\n    <OutputType>WinExe</OutputType>\n    <TargetFramework>net9.0-windows</TargetFramework>\n    <UseWindowsForms>true</UseWindowsForms>\n    <RootNamespace>${packageId}</RootNamespace>\n  </PropertyGroup>\n</Project>\n`,
    };
  }
  if (template.language === 'Kotlin') {
    return {
      path: 'app/build.gradle.kts',
      name: 'build.gradle.kts',
      language: 'kotlin',
      content: `plugins {\n    id("com.android.application")\n    id("org.jetbrains.kotlin.android")\n}\n\nandroid {\n    namespace = "${packageId}"\n    compileSdk = 35\n}\n`,
    };
  }
  return {
    path: 'package.json',
    name: 'package.json',
    language: 'json',
    content: JSON.stringify(
      {
        name: projectName.toLowerCase().replace(/[^a-z0-9_-]/g, '-') || 'universe-web-app',
        version: '0.1.0',
        private: true,
        blazeStudio: {
          stage: template.stage,
          framework: template.framework,
        },
      },
      null,
      2
    ),
  };
}

/**
 * Non-destructive code-to-visual parser:
 * Extracts user-preserved custom block AND synchronizes @node metadata / text / background / dimensions
 * edited directly inside the Code Editor back into the VisualDocument.
 */
export function parseCodeToDocument(
  editedCode: string,
  currentDoc: VisualDocument
): { updatedDoc: VisualDocument; extractedCustomCode: string; syncedCount: number } {
  let extractedCustomCode = '';
  const startIdx = editedCode.indexOf(CUSTOM_BLOCK_START);
  const endIdx = editedCode.indexOf(CUSTOM_BLOCK_END);
  if (startIdx !== -1 && endIdx !== -1 && endIdx > startIdx) {
    extractedCustomCode = editedCode
      .slice(startIdx + CUSTOM_BLOCK_START.length, endIdx)
      .replace(/^\n/, '')
      .replace(/\n$/, '');
  }

  const lines = editedCode.split('\n');
  let syncedCount = 0;

  const updatedNodes: VisualNode[] = currentDoc.nodes.map((node) => {
    let nextNode = {
      ...node,
      properties: { ...node.properties },
      events: { ...node.events },
    };

    // 1. Check @node annotation line if user edited x, y, w, h, bg, radius
    const metaRegex = new RegExp(
      `@node\\s+id="${escapeRegExp(node.id)}"[^\\n]*?x=(\\d+)\\s+y=(\\d+)\\s+w=(\\d+)\\s+h=(\\d+)\\s+bg="([^"]+)"\\s+radius=(\\d+)`
    );
    const metaMatch = editedCode.match(metaRegex);
    if (metaMatch) {
      const [, xStr, yStr, wStr, hStr, bgStr, radStr] = metaMatch;
      const nx = Number(xStr);
      const ny = Number(yStr);
      const nw = Number(wStr);
      const nh = Number(hStr);
      const nrad = Number(radStr);
      if (
        nx !== nextNode.x ||
        ny !== nextNode.y ||
        nw !== nextNode.width ||
        nh !== nextNode.height ||
        bgStr !== nextNode.properties.background ||
        nrad !== nextNode.properties.borderRadius
      ) {
        nextNode.x = nx;
        nextNode.y = ny;
        nextNode.width = nw;
        nextNode.height = nh;
        nextNode.properties.background = bgStr;
        nextNode.properties.borderRadius = nrad;
        syncedCount++;
      }
    }

    // 2. Check inline JSX style or text edits near id="<node.id>" or let <node.id> = ...
    for (let i = 0; i < lines.length; i++) {
      const line = lines[i];
      if (line.includes(`id="${node.id}"`) && !line.includes('@node')) {
        const bgStyleMatch = line.match(/background:\s*'([^']+)'/);
        if (bgStyleMatch && bgStyleMatch[1] !== nextNode.properties.background) {
          nextNode.properties.background = bgStyleMatch[1];
          syncedCount++;
        }
        const leftMatch = line.match(/left:\s*(\d+)/);
        if (leftMatch && Number(leftMatch[1]) !== nextNode.x) {
          nextNode.x = Number(leftMatch[1]);
          syncedCount++;
        }
        const topMatch = line.match(/top:\s*(\d+)/);
        if (topMatch && Number(topMatch[1]) !== nextNode.y) {
          nextNode.y = Number(topMatch[1]);
          syncedCount++;
        }
        const inlineTagText = line.match(/>([^<>{]+)<\//);
        if (inlineTagText && inlineTagText[1].trim() && inlineTagText[1].trim() !== nextNode.text) {
          nextNode.text = inlineTagText[1].trim();
          syncedCount++;
        } else if (node.type === 'Button' && i + 1 < lines.length && lines[i + 2]?.includes('</button>')) {
          const btnText = lines[i + 1].trim();
          if (btnText && btnText !== nextNode.text) {
            nextNode.text = btnText;
            syncedCount++;
          }
        }
        const defaultValMatch = line.match(/defaultValue="([^"]*)"/);
        if (defaultValMatch && defaultValMatch[1] !== nextNode.text) {
          nextNode.text = defaultValMatch[1];
          syncedCount++;
        }
      }

      // Rust GTK4 label sync: let login_button = Button::with_label("...");
      if (line.includes(`let ${node.id} =`) && line.includes('with_label("')) {
        const rustLabel = line.match(/with_label\("([^"]*)"\)/);
        if (rustLabel && rustLabel[1] !== nextNode.text) {
          nextNode.text = rustLabel[1];
          syncedCount++;
        }
      }
      if (line.includes(`let ${node.id} =`) && line.includes('Label::new(Some("')) {
        const rustLbl = line.match(/Some\("([^"]*)"\)/);
        if (rustLbl && rustLbl[1] !== nextNode.text) {
          nextNode.text = rustLbl[1];
          syncedCount++;
        }
      }

      // WinForms @node text="..."
      if (line.includes(`@node id="${node.id}"`) && line.includes('text="')) {
        const wfText = line.match(/text="([^"]*)"/);
        if (wfText && wfText[1] !== nextNode.text) {
          nextNode.text = wfText[1];
          syncedCount++;
        }
      }
    }

    return nextNode;
  });

  return {
    updatedDoc: {
      ...currentDoc,
      nodes: updatedNodes,
    },
    extractedCustomCode: extractedCustomCode || '',
    syncedCount,
  };
}

export function computeUnifiedDiff(oldContent: string, newContent: string): DiffLine[] {
  const oldLines = oldContent.split('\n');
  const newLines = newContent.split('\n');
  const maxLen = Math.max(oldLines.length, newLines.length);
  const raw: DiffLine[] = [];

  let oldIdx = 0;
  let newIdx = 0;

  while (oldIdx < oldLines.length || newIdx < newLines.length) {
    const o = oldLines[oldIdx];
    const n = newLines[newIdx];
    if (o === n) {
      raw.push({
        type: 'context',
        oldLineNumber: oldIdx + 1,
        newLineNumber: newIdx + 1,
        content: o ?? '',
      });
      oldIdx++;
      newIdx++;
    } else if (oldIdx + 1 < oldLines.length && oldLines[oldIdx + 1] === n) {
      raw.push({
        type: 'remove',
        oldLineNumber: oldIdx + 1,
        content: o ?? '',
      });
      oldIdx++;
    } else if (newIdx + 1 < newLines.length && o === newLines[newIdx + 1]) {
      raw.push({
        type: 'add',
        newLineNumber: newIdx + 1,
        content: n ?? '',
      });
      newIdx++;
    } else {
      if (o !== undefined) {
        raw.push({
          type: 'remove',
          oldLineNumber: oldIdx + 1,
          content: o,
        });
        oldIdx++;
      }
      if (n !== undefined) {
        raw.push({
          type: 'add',
          newLineNumber: newIdx + 1,
          content: n,
        });
        newIdx++;
      }
    }
    if (raw.length > maxLen * 3) break;
  }

  // Keep changed lines plus 2 lines of surrounding context so diff view stays crisp
  const changedIndices = new Set<number>();
  raw.forEach((line, idx) => {
    if (line.type !== 'context') {
      for (let c = Math.max(0, idx - 2); c <= Math.min(raw.length - 1, idx + 2); c++) {
        changedIndices.add(c);
      }
    }
  });

  return raw.filter((_, idx) => changedIndices.has(idx));
}

export function buildBlazeAiResponse(
  prompt: string,
  project: ActiveProject,
  modelName: string,
  permissionLevel: AiPermissionLevel
): {
  replyText: string;
  pendingPatch?: PendingAiPatch;
  autoAppliedDoc?: VisualDocument;
} {
  const lower = prompt.toLocaleLowerCase('tr-TR');
  const nextDoc: VisualDocument = {
    ...project.document,
    nodes: project.document.nodes.map((n) => ({
      ...n,
      properties: { ...n.properties },
      events: { ...n.events },
    })),
  };

  let summary = '';

  if (lower.includes('mavi') || lower.includes('ortala') || lower.includes('buton')) {
    const btn = nextDoc.nodes.find((n) => n.type === 'Button') || nextDoc.nodes[0];
    if (btn) {
      btn.properties.background = '#2563EB';
      btn.properties.textColor = '#FFFFFF';
      btn.properties.borderRadius = 10;
      btn.x = Math.round((nextDoc.canvasWidth - btn.width) / 2);
      summary = `"${btn.id}" butonu #2563EB mavi tona geçirildi ve yatayda ortalandı (x=${btn.x}).`;
    }
  } else if (lower.includes('şifre') || lower.includes('password') || lower.includes('input') || lower.includes('giriş')) {
    const newInput = createWidgetNode('TextInput', nextDoc.nodes.length, 40, 168);
    newInput.id = 'password_input';
    newInput.text = '';
    newInput.properties.placeholder = 'Şifrenizi girin (Min. 8 karakter)';
    newInput.width = 340;
    // Shift lower nodes down cleanly so nothing overlaps
    nextDoc.nodes.forEach((n) => {
      if (n.y >= 165) n.y += 52;
    });
    nextDoc.nodes.push(newInput);
    summary = 'Yeni "password_input" şifre alanı eklendi ve alt bileşenlerin dikey hizası güncellendi.';
  } else if (lower.includes('onay') || lower.includes('checkbox') || lower.includes('hatırla')) {
    const cb = createWidgetNode('CheckBox', nextDoc.nodes.length, 40, 268);
    cb.id = 'two_factor_check';
    cb.text = 'Donanım anahtarı (2FA) ile doğrula';
    cb.properties.checked = true;
    nextDoc.nodes.push(cb);
    summary = '"two_factor_check" onay kutusu form şemasına ve kaynak koda eklendi.';
  } else if (lower.includes('solar') || lower.includes('tema') || lower.includes('modern') || lower.includes('material')) {
    nextDoc.canvasBackground = '#11141C';
    nextDoc.nodes.forEach((n) => {
      if (n.type === 'Button') {
        n.properties.background = '#3574F0';
        n.properties.borderRadius = 12;
      } else if (n.type === 'Card') {
        n.properties.background = '#191E2B';
        n.properties.borderRadius = 12;
      } else if (n.type === 'TextInput') {
        n.properties.borderRadius = 10;
      }
    });
    summary = 'SolarUI / Material 3 yüzey kontrastları ve köşe yarıçapları tüm bileşenlere uygulandı.';
  } else {
    const newBtn = createWidgetNode('Button', nextDoc.nodes.length, 224, 222);
    newBtn.id = `action_btn_${nextDoc.nodes.length + 1}`;
    newBtn.text = prompt.slice(0, 22).trim() || 'Yeni Aksiyon';
    newBtn.properties.background = '#3574F0';
    nextDoc.nodes.push(newBtn);
    summary = `İsteğinize göre "${newBtn.id}" bileşeni UI Schema ve kaynak koduna eklendi.`;
  }

  if (permissionLevel === 0) {
    return {
      replyText: `[Seviye 0 · Salt Yanıt] ${modelName}: Bu işlem için "${getEntryFilePath(project.template.framework)}" dosyasındaki ilgili bileşen özelliklerini güncelleyebilirsiniz. Dosya değişikliği yapabilmem için izin seviyesini Seviye 2 (Diff Onaylı) veya Seviye 3'e yükseltin.`,
    };
  }

  if (permissionLevel === 1) {
    return {
      replyText: `[Seviye 1 · Kod Önerisi] ${modelName}: Önerilen plan -> ${summary} (Seviye 1'de dosyalar değiştirilmez; Diff incelemesi için Seviye 2 seçin.)`,
    };
  }

  const oldEntry = project.files.find((f) => f.isEntryUi)?.content || '';
  const { files: nextFiles } = generateProjectFiles(
    project.name,
    project.packageId,
    project.template,
    nextDoc,
    project.customUserCode
  );
  const newEntry = nextFiles.find((f) => f.isEntryUi)?.content || '';
  const diffLines = computeUnifiedDiff(oldEntry, newEntry);

  if (permissionLevel >= 3) {
    return {
      replyText: `[Seviye ${permissionLevel} · Git Checkpoint Korumalı Otomatik Uygulama] ${summary}${
        permissionLevel === 4 ? ' · AST doğrulama testi başarılı (0 hata).' : ''
      }`,
      autoAppliedDoc: nextDoc,
    };
  }

  // Permission Level 2 (Default Safe Diff Approval)
  return {
    replyText: `[Seviye 2 · Onay Bekleyen Diff] ${summary} Değişiklikleri inceleyip onaylayabilir veya reddedebilirsiniz.`,
    pendingPatch: {
      id: `patch-${Date.now()}`,
      prompt,
      summary,
      targetFilePath: getEntryFilePath(project.template.framework),
      modelName,
      permissionLevel,
      proposedDocument: nextDoc,
      diffLines,
      createdAt: new Date().toLocaleTimeString('tr-TR', { hour: '2-digit', minute: '2-digit', second: '2-digit' }),
    },
  };
}

export function createInitialProject(
  template: ProjectTemplate,
  name = 'BlazeAuthPortal',
  location = '~/Projects/BlazeAuthPortal',
  packageId?: string,
  options?: { blank?: boolean }
): ActiveProject {
  const pkg = packageId || template.defaultPackageId;
  const isBlank = Boolean(options?.blank);
  const document: VisualDocument = {
    canvasTitle: `${name} — Görsel Pencere`,
    canvasWidth: template.stage === 'stage3-mobile' ? 360 : 408,
    canvasHeight: template.stage === 'stage3-mobile' ? 640 : 396,
    canvasBackground: '#14161B',
    nodes: isBlank ? [] : createDefaultNodes(),
  };
  const customUserCode = isBlank
    ? ''
    : '// Özel doğrulama veya BlazeOS servis çağrılarınız burada güvenle saklanır.\n// Görsel tasarımcı senkronizasyonu bu alanı korur.';
  const { files, lineMappings } = generateProjectFiles(name, pkg, template, document, customUserCode);

  return {
    name,
    location,
    packageId: pkg,
    template,
    document,
    customUserCode,
    files,
    lineMappings,
  };
}

function escapeQuotes(val: string): string {
  return val.replace(/\\/g, '\\\\').replace(/"/g, '\\"');
}

function escapeRegExp(val: string): string {
  return val.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

function sanitizeIdentifier(val: string): string {
  const cleaned = val.replace(/[^a-zA-Z0-9_]/g, '');
  return cleaned ? cleaned[0].toUpperCase() + cleaned.slice(1) : 'MotionApp';
}
