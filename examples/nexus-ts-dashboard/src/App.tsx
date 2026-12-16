import React, { useState } from 'react';
import { averageCpu, ClusterNode } from './metrics';

// @blaze-user-code:start
const INITIAL_NODES: ClusterNode[] = [
  { id: 'eu-west-1', region: 'Frankfurt', cpuPercent: 34, status: 'online' },
  { id: 'tr-ist-1', region: 'Istanbul', cpuPercent: 48, status: 'online' },
];
// @blaze-user-code:end

export default function NexusDashboard() {
  const [statusLog, setStatusLog] = useState('Hazır');
  const avg = averageCpu(INITIAL_NODES);

  function handleRefresh() {
    setStatusLog(`Ortalama CPU: %${avg}`);
  }

  return (
    <main data-status={statusLog} style={{ position: 'relative', width: 420, minHeight: 360, background: '#14161B' }}>
      {/* @node id="dash_title" type="Heading" x=28 y=24 w=340 h=36 bg="transparent" radius=0 */}
      <h1 id="dash_title" style={{ position: 'absolute', left: 28, top: 24, width: 340, color: '#E2E4E8', fontSize: 18 }}>
        Nexus Telemetri Paneli
      </h1>
      {/* @node id="refresh_btn" type="Button" x=28 y=96 w=180 h=40 bg="#2B5B84" radius=6 */}
      <button id="refresh_btn" onClick={handleRefresh} style={{ position: 'absolute', left: 28, top: 96, width: 180, height: 40, background: '#2B5B84', color: '#FFFFFF', borderRadius: 6 }}>
        Metrikleri Yenile
      </button>
    </main>
  );
}
