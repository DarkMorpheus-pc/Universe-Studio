export type DesignerStage = 'stage1-web' | 'stage2-desktop' | 'stage3-mobile';

export type FrameworkKind =
  | 'react-tsx'
  | 'html-css-ts'
  | 'vue-sfc'
  | 'rust-gtk4'
  | 'qt6-qml'
  | 'rust-egui'
  | 'rust-slint'
  | 'csharp-winforms'
  | 'csharp-wpf'
  | 'kotlin-compose'
  | 'android-xml'
  | 'flutter-dart';

export interface SdkDependency {
  id: string;
  name: string;
  version: string;
  sizeMb: number;
  required: boolean;
  installed: boolean;
  description: string;
}

export interface WorkloadItem {
  id: string;
  stage: DesignerStage;
  stageLabel: string;
  title: string;
  subtitle: string;
  languages: string[];
  selected: boolean;
  installed: boolean;
  includedTools: string[];
  dependencies: SdkDependency[];
}

export interface ProjectTemplate {
  id: string;
  name: string;
  description: string;
  language: string;
  platform: 'Web' | 'BlazeOS / Linux' | 'Windows' | 'Cross-Platform' | 'Android';
  stage: DesignerStage;
  stageBadge: string;
  framework: FrameworkKind;
  workloadId: string;
  defaultPackageId: string;
  tags: string[];
}

export type WidgetType =
  | 'Heading'
  | 'Label'
  | 'Button'
  | 'TextInput'
  | 'CheckBox'
  | 'Slider'
  | 'Select'
  | 'Card'
  | 'ListView';

export interface VisualNodeProperties {
  background: string;
  textColor: string;
  borderRadius: number;
  fontSize: number;
  placeholder?: string;
  checked?: boolean;
  sliderValue?: number;
  options?: string[];
  align?: 'left' | 'center' | 'right';
  borderColor?: string;
}

export interface VisualNodeEvents {
  click?: string;
  change?: string;
}

export interface VisualNode {
  id: string;
  type: WidgetType;
  text: string;
  x: number;
  y: number;
  width: number;
  height: number;
  visible: boolean;
  enabled: boolean;
  properties: VisualNodeProperties;
  events: VisualNodeEvents;
}

export interface VisualDocument {
  canvasTitle: string;
  canvasWidth: number;
  canvasHeight: number;
  canvasBackground: string;
  nodes: VisualNode[];
}

export interface NodeLineMapping {
  nodeId: string;
  filePath: string;
  declarationLine: number;
  handlerLine?: number;
}

export interface ProjectFile {
  path: string;
  name: string;
  language: string;
  content: string;
  isEntryUi?: boolean;
  isSchema?: boolean;
  readOnly?: boolean;
}

export type AiPermissionLevel = 0 | 1 | 2 | 3 | 4;

export interface DiffLine {
  type: 'context' | 'remove' | 'add';
  oldLineNumber?: number;
  newLineNumber?: number;
  content: string;
}

export interface PendingAiPatch {
  id: string;
  planToken?: string;
  personaId?: string;
  prompt: string;
  summary: string;
  targetFilePath: string;
  modelName: string;
  permissionLevel: AiPermissionLevel;
  proposedDocument?: VisualDocument;
  proposedContent?: string;
  diffLines: DiffLine[];
  createdAt: string;
}

export interface GitCheckpoint {
  id: string;
  label: string;
  timestamp: string;
  documentSnapshot: VisualDocument;
  customUserCodeSnapshot: string;
}

export interface OutputLogEntry {
  id: string;
  timestamp: string;
  source: 'BlazeCore' | 'LSP' | 'Designer' | 'BlazeAI' | 'Build';
  level: 'info' | 'success' | 'warn' | 'error';
  message: string;
}

export interface ActiveFileTreeNode {
  name: string;
  path: string;
  isDir: boolean;
  children: ActiveFileTreeNode[];
}

export interface ActiveProject {
  name: string;
  location: string;
  diskRootPath?: string;
  packageId: string;
  template: ProjectTemplate;
  document: VisualDocument;
  customUserCode: string;
  files: ProjectFile[];
  fileTree?: ActiveFileTreeNode[];
  lineMappings: Record<string, NodeLineMapping>;
}

export type UiFontChoice =
  | 'Google Sans Flex'
  | 'Plus Jakarta Sans'
  | 'DM Sans'
  | 'System UI';

export type MonoFontChoice =
  | 'JetBrains Mono'
  | 'Fira Code'
  | 'System Monospace';

export interface IdePreferences {
  uiFont: UiFontChoice;
  monoFont: MonoFontChoice;
  editorFontSize: number;
  snapToGrid: boolean;
}

export interface PanelLayoutSizes {
  explorerWidth: number;
  leftWorkspacePercent: number;
  rightDockWidth: number;
  toolboxHeightPercent: number;
  bottomPanelHeight: number;
  bottomLeftPercent: number;
}

