// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Beryl's icon set: Hugeicons free (MIT), stroke-rounded, drawn at 1.5 px (D-050).
 * Every icon in the UI comes from here, so one place decides the set, stroke and size.
 */

import {
  Activity01Icon,
  Add01Icon,
  AiChat02Icon,
  Alert02Icon,
  ArrowDown01Icon,
  ArrowRight01Icon,
  ArrowShrink02Icon,
  ArrowTurnBackwardIcon,
  ArrowUp02Icon,
  Brain02Icon,
  BubbleChatIcon,
  Cancel01Icon,
  CheckListIcon,
  CircleIcon,
  Clock01Icon,
  CommandIcon,
  ComponentIcon,
  ComputerIcon,
  Copy01Icon,
  Cursor02Icon,
  CursorRectangleSelection01Icon,
  DashboardSquare02Icon,
  Delete02Icon,
  DiamondIcon,
  Download04Icon,
  Figma,
  File02Icon,
  FileImportIcon,
  Folder01Icon,
  FolderAddIcon,
  FolderOpenIcon,
  FrameIcon,
  GlobeIcon,
  HandGrabIcon,
  HandIcon,
  HardDrive,
  Home01Icon,
  Image02Icon,
  InformationCircleIcon,
  KeyboardIcon,
  Layers01Icon,
  LayoutBottomIcon,
  LayoutRightIcon,
  Loading03Icon,
  MapsIcon,
  MinusSignIcon,
  Moon02Icon,
  MoreHorizontalIcon,
  PaintBoardIcon,
  PauseIcon,
  PencilEdit02Icon,
  PenTool03Icon,
  PictureInPictureOnIcon,
  PinIcon,
  PinOffIcon,
  PlayIcon,
  Plug01Icon,
  RepeatIcon,
  Search01Icon,
  Settings02Icon,
  Share08Icon,
  Shield01Icon,
  ShieldCheckIcon,
  SidebarLeftIcon,
  SourceCodeIcon,
  SparklesIcon,
  SquareIcon,
  SquareLock02Icon,
  SquareUnlock02Icon,
  Sun03Icon,
  TextIcon,
  Tick02Icon,
  Unlink02Icon,
  UserIcon,
  UserMultipleIcon,
  Video01Icon,
  ViewIcon,
  ViewOffSlashIcon,
  WorkflowIcon,
} from '@hugeicons/core-free-icons'
import { HugeiconsIcon, type IconSvgElement } from '@hugeicons/react'
import type { CSSProperties } from 'react'

export interface IconProps {
  size?: number
  strokeWidth?: number
  className?: string
  style?: CSSProperties
  'aria-hidden'?: boolean
}

export type IconType = (props: IconProps) => React.JSX.Element

/** Built once per icon at module load, never during render. */
function make(svg: IconSvgElement, name: string): IconType {
  // biome-ignore lint/correctness/noComponentHookFactories: called only at module scope to build the fixed icon map
  const C = ({ size = 16, strokeWidth = 1.5, className, style }: IconProps) => (
    <HugeiconsIcon
      icon={svg}
      size={size}
      strokeWidth={strokeWidth}
      className={className ? `shrink-0 ${className}` : 'shrink-0'}
      style={style}
      aria-hidden
      focusable={false}
    />
  )
  C.displayName = `Icon(${name})`
  return C
}

export const I = {
  move: make(Cursor02Icon, 'move'),
  hand: make(HandGrabIcon, 'hand'),
  frame: make(FrameIcon, 'frame'),
  rect: make(SquareIcon, 'rect'),
  ellipse: make(CircleIcon, 'ellipse'),
  pen: make(PenTool03Icon, 'pen'),
  text: make(TextIcon, 'text'),
  eye: make(ViewIcon, 'eye'),
  eyeOff: make(ViewOffSlashIcon, 'eyeOff'),
  lock: make(SquareLock02Icon, 'lock'),
  unlock: make(SquareUnlock02Icon, 'unlock'),
  comment: make(BubbleChatIcon, 'comment'),
  design: make(CursorRectangleSelection01Icon, 'design'),

  plus: make(Add01Icon, 'plus'),
  minus: make(MinusSignIcon, 'minus'),
  close: make(Cancel01Icon, 'close'),
  chevronDown: make(ArrowDown01Icon, 'chevronDown'),
  chevronRight: make(ArrowRight01Icon, 'chevronRight'),
  check: make(Tick02Icon, 'check'),
  more: make(MoreHorizontalIcon, 'more'),
  search: make(Search01Icon, 'search'),
  command: make(CommandIcon, 'command'),

  import: make(FileImportIcon, 'import'),
  export: make(Download04Icon, 'export'),
  share: make(Share08Icon, 'share'),
  play: make(PlayIcon, 'play'),
  pause: make(PauseIcon, 'pause'),
  retry: make(RepeatIcon, 'retry'),
  plug: make(Plug01Icon, 'plug'),
  sparkles: make(SparklesIcon, 'sparkles'),
  agent: make(AiChat02Icon, 'agent'),
  send: make(ArrowUp02Icon, 'send'),
  people: make(UserMultipleIcon, 'people'),
  user: make(UserIcon, 'user'),

  sun: make(Sun03Icon, 'sun'),
  moon: make(Moon02Icon, 'moon'),
  system: make(ComputerIcon, 'system'),
  settings: make(Settings02Icon, 'settings'),
  paint: make(PaintBoardIcon, 'paint'),
  keyboard: make(KeyboardIcon, 'keyboard'),
  info: make(InformationCircleIcon, 'info'),

  page: make(File02Icon, 'page'),
  layers: make(Layers01Icon, 'layers'),
  assets: make(DashboardSquare02Icon, 'assets'),
  component: make(ComponentIcon, 'component'),
  instance: make(DiamondIcon, 'instance'),
  detach: make(Unlink02Icon, 'detach'),
  code: make(SourceCodeIcon, 'code'),
  folder: make(Folder01Icon, 'folder'),
  folderAdd: make(FolderAddIcon, 'folderAdd'),
  saved: make(HardDrive, 'saved'),
  figma: make(Figma, 'figma'),
  home: make(Home01Icon, 'home'),
  pin: make(PinIcon, 'pin'),
  unpin: make(PinOffIcon, 'unpin'),
  folderOpen: make(FolderOpenIcon, 'folder-open'),
  clock: make(Clock01Icon, 'clock'),
  copy: make(Copy01Icon, 'copy'),
  trash: make(Delete02Icon, 'trash'),
  alert: make(Alert02Icon, 'alert'),
  restore: make(ArrowTurnBackwardIcon, 'restore'),
  image: make(Image02Icon, 'image'),
  web: make(GlobeIcon, 'web'),
  video: make(Video01Icon, 'video'),
  spinner: make(Loading03Icon, 'spinner'),
  prototype: make(WorkflowIcon, 'prototype'),

  tasks: make(CheckListIcon, 'tasks'),
  activity: make(Activity01Icon, 'activity'),
  minimap: make(MapsIcon, 'minimap'),
  panels: make(SidebarLeftIcon, 'panels'),
  dockRight: make(LayoutRightIcon, 'dockRight'),
  dockBottom: make(LayoutBottomIcon, 'dockBottom'),
  float: make(PictureInPictureOnIcon, 'float'),
  collapse: make(ArrowShrink02Icon, 'collapse'),
  effort: make(Brain02Icon, 'effort'),
  access: make(Shield01Icon, 'access'),
  accessSupervised: make(HandIcon, 'access-supervised'),
  accessEdits: make(PencilEdit02Icon, 'access-edits'),
  accessAuto: make(ShieldCheckIcon, 'access-auto'),
  accessFull: make(SquareUnlock02Icon, 'access-full'),
}
