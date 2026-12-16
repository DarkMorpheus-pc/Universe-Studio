export interface ClusterNode {
  id: string;
  region: string;
  cpuPercent: number;
  status: 'online' | 'degraded';
}

export function averageCpu(nodes: ClusterNode[]): number {
  if (nodes.length === 0) return 0;
  const total = nodes.reduce((acc, n) => acc + n.cpuPercent, 0);
  return Math.round((total / nodes.length) * 10) / 10;
}
