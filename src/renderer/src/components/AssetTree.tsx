import { useMemo, useState } from 'react';
import type { AssetEntry } from '../../../shared/types';
import { useI18n } from '../i18n';

interface Props {
  assets: AssetEntry[];
  selectedId: string | null;
  onSelect(asset: AssetEntry): void;
}

interface TreeNode {
  name: string;
  path: string;
  children: Map<string, TreeNode>;
  assets: AssetEntry[];
  /** 含子目录的递归资产数 */
  count: number;
}

/**
 * Asset Classes 标签页：按目录层级聚合的树视图。
 * 目录可展开/折叠，文件是叶子（点击联动右侧预览）。
 */
export default function AssetTree({ assets, selectedId, onSelect }: Props) {
  const { t } = useI18n();
  const [expanded, setExpanded] = useState<Set<string>>(() => new Set(['.']));

  const root = useMemo(() => buildTree(assets), [assets]);

  const toggle = (path: string) => {
    setExpanded((prev) => {
      const next = new Set(prev);
      if (next.has(path)) next.delete(path);
      else next.add(path);
      return next;
    });
  };

  return (
    <div className="asset-tree">
      {root.children.size === 0 && root.assets.length === 0 && (
        <div className="empty-hint">{t('list.empty')}</div>
      )}
      <NodeView
        node={root}
        depth={0}
        expanded={expanded}
        toggle={toggle}
        selectedId={selectedId}
        onSelect={onSelect}
      />
    </div>
  );
}

function buildTree(assets: AssetEntry[]): TreeNode {
  const root: TreeNode = { name: '', path: '.', children: new Map(), assets: [], count: 0 };

  for (const asset of assets) {
    const segments = asset.container === '.' ? [] : asset.container.split('/');
    let node = root;
    let path = '';
    for (const seg of segments) {
      path = path ? `${path}/${seg}` : seg;
      let child = node.children.get(seg);
      if (!child) {
        child = { name: seg, path, children: new Map(), assets: [], count: 0 };
        node.children.set(seg, child);
      }
      node = child;
    }
    node.assets.push(asset);
  }

  // 自底向上统计递归数量
  const countUp = (node: TreeNode): number => {
    let n = node.assets.length;
    for (const child of node.children.values()) n += countUp(child);
    node.count = n;
    return n;
  };
  countUp(root);
  return root;
}

interface NodeViewProps {
  node: TreeNode;
  depth: number;
  expanded: Set<string>;
  toggle(path: string): void;
  selectedId: string | null;
  onSelect(asset: AssetEntry): void;
}

function NodeView({ node, depth, expanded, toggle, selectedId, onSelect }: NodeViewProps) {
  const dirs = [...node.children.values()].sort((a, b) => a.name.localeCompare(b.name));
  const files = [...node.assets].sort((a, b) => a.name.localeCompare(b.name));

  return (
    <>
      {dirs.map((dir) => {
        const isOpen = expanded.has(dir.path);
        return (
          <div key={dir.path}>
            <div
              className="tree-row tree-dir"
              style={{ paddingLeft: 8 + depth * 16 }}
              onClick={() => toggle(dir.path)}
            >
              <span className="tree-arrow">{isOpen ? '▾' : '▸'}</span>
              <span className="tree-icon">📁</span>
              <span className="tree-name">{dir.name}</span>
              <span className="tree-count">{dir.count}</span>
            </div>
            {isOpen && (
              <NodeView
                node={dir}
                depth={depth + 1}
                expanded={expanded}
                toggle={toggle}
                selectedId={selectedId}
                onSelect={onSelect}
              />
            )}
          </div>
        );
      })}
      {files.map((asset) => (
        <div
          key={asset.id}
          className={asset.id === selectedId ? 'tree-row tree-file selected' : 'tree-row tree-file'}
          style={{ paddingLeft: 8 + depth * 16 }}
          onClick={() => onSelect(asset)}
        >
          <span className="tree-arrow" />
          <span className="tree-icon">{typeIcon(asset.type, asset.encrypted)}</span>
          <span className="tree-name">{asset.name}</span>
        </div>
      ))}
    </>
  );
}

function typeIcon(type: AssetEntry['type'], encrypted: boolean): string {
  const lock = encrypted ? '🔒' : '';
  switch (type) {
    case 'texture': return `🖼${lock}`;
    case 'audio': return `🎵${lock}`;
    case 'video': return `🎬${lock}`;
    case 'data': return `📄${lock}`;
    case 'font': return `🔤${lock}`;
    case 'archive': return `📦${lock}`;
    default: return `📃${lock}`;
  }
}
