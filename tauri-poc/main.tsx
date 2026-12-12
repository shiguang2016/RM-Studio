import React, { useEffect, useRef, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { open } from '@tauri-apps/plugin-dialog';
import './styles.css';

function App() {
  const [directory, setDirectory] = useState('');
  const [imageUrl, setImageUrl] = useState('');
  const [message, setMessage] = useState('等待验证');
  const [progress, setProgress] = useState(0);
  const imageUrlRef = useRef('');

  useEffect(() => {
    const unlisteners = [
      listen<number>('probe://progress', (event) => setProgress(event.payload)),
      listen('probe://cancelled', () => setMessage('任务已取消')),
      listen('probe://complete', () => setMessage('任务已完成'))
    ];
    return () => {
      for (const pending of unlisteners) void pending.then((unlisten) => unlisten());
      if (imageUrlRef.current) URL.revokeObjectURL(imageUrlRef.current);
    };
  }, []);

  function replaceImage(bytes: ArrayBuffer) {
    const data = new Uint8Array(bytes);
    const signature = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
    if (!signature.every((value, index) => data[index] === value)) {
      throw new Error('返回内容不是有效 PNG');
    }
    if (imageUrlRef.current) URL.revokeObjectURL(imageUrlRef.current);
    const url = URL.createObjectURL(new Blob([bytes], { type: 'image/png' }));
    imageUrlRef.current = url;
    setImageUrl(url);
    setMessage(`二进制验证通过：${bytes.byteLength} 字节，ArrayBuffer 直收`);
  }

  async function chooseDirectory() {
    const path = await open({ directory: true, title: '选择验证目录' });
    if (typeof path === 'string') {
      setDirectory(path);
      setMessage('目录选择验证通过');
    }
  }

  async function choosePng() {
    const path = await open({
      title: '选择一张 PNG',
      filters: [{ name: 'PNG', extensions: ['png'] }]
    });
    if (typeof path !== 'string') return;
    try {
      const bytes = await invoke<ArrayBuffer>('read_binary', { path });
      replaceImage(bytes);
      try {
        await invoke('read_binary', { path: `${path}.missing` });
        throw new Error('缺失文件未返回预期错误');
      } catch (error) {
        if ((error as { code?: unknown })?.code !== 'io_error') throw error;
        setMessage((current) => `${current}；结构化错误验证通过`);
      }
    } catch (error) {
      setMessage(`验证失败：${String(error)}`);
    }
  }

  async function startJob() {
    setProgress(0);
    setMessage('任务运行中');
    await invoke('start_probe_job');
  }

  return (
    <main>
      <p className="eyebrow">RUST + TAURI V2 · 阶段 1</p>
      <h1>技术验证</h1>
      <p className="description">此独立诊断页用于验证原生对话框、原始二进制 IPC、PNG 显示、事件与取消。</p>
      <section>
        <button onClick={() => void chooseDirectory()}>选择目录</button>
        <button onClick={() => void choosePng()}>读取并显示 PNG</button>
      </section>
      {directory && <p className="path">{directory}</p>}
      {imageUrl && <img className="preview" src={imageUrl} alt="通过 Rust 二进制通道读取的 PNG" />}
      <section>
        <button onClick={() => void startJob()}>开始进度任务</button>
        <button className="secondary" onClick={() => void invoke('cancel_probe_job')}>取消任务</button>
      </section>
      <progress max="100" value={progress} />
      <p className="status" role="status">{message} · {progress}%</p>
    </main>
  );
}

createRoot(document.getElementById('root')!).render(<App />);
