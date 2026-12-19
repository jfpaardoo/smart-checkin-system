import React, { forwardRef, useEffect, useImperativeHandle, useRef } from 'react';
import SignaturePad from 'signature_pad';

function scanRowOpaqueBounds(data, width, y, bounds) {
  const rowOffset = y * width;
  for (let x = 0; x < width; x++) {
    if (data[(rowOffset + x) * 4 + 3] === 0) continue;
    bounds.minX = Math.min(bounds.minX, x);
    bounds.maxX = Math.max(bounds.maxX, x);
    bounds.minY = Math.min(bounds.minY, y);
    bounds.maxY = Math.max(bounds.maxY, y);
  }
}

function findOpaqueBounds(data, width, height) {
  const bounds = { minX: width, minY: height, maxX: -1, maxY: -1 };
  for (let y = 0; y < height; y++) {
    scanRowOpaqueBounds(data, width, y, bounds);
  }
  return bounds;
}

function getTrimmedSignatureCanvas(sourceCanvas) {
  if (!sourceCanvas) return null;
  const ctx = sourceCanvas.getContext('2d', { willReadFrequently: true });
  const { width, height } = sourceCanvas;
  if (!ctx || width === 0 || height === 0) return sourceCanvas;

  const { data } = ctx.getImageData(0, 0, width, height);
  const { minX, minY, maxX, maxY } = findOpaqueBounds(data, width, height);
  if (maxX < minX || maxY < minY) return sourceCanvas;

  const trimmedWidth = maxX - minX + 1;
  const trimmedHeight = maxY - minY + 1;
  const trimmedCanvas = document.createElement('canvas');
  trimmedCanvas.width = trimmedWidth;
  trimmedCanvas.height = trimmedHeight;
  trimmedCanvas.getContext('2d')?.drawImage(
    sourceCanvas,
    minX,
    minY,
    trimmedWidth,
    trimmedHeight,
    0,
    0,
    trimmedWidth,
    trimmedHeight
  );
  return trimmedCanvas;
}

const SignaturePadCanvas = forwardRef(({ penColor = '#000000', canvasProps = {} }, ref) => {
  const canvasRef = useRef(null);
  const padRef = useRef(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return undefined;

    const pad = new SignaturePad(canvas, { penColor });
    padRef.current = pad;

    return () => {
      pad.off();
      padRef.current = null;
    };
  }, [penColor]);

  useImperativeHandle(ref, () => ({
    clear: () => {
      padRef.current?.clear();
    },
    isEmpty: () => {
      return padRef.current ? padRef.current.isEmpty() : true;
    },
    getCanvas: () => canvasRef.current,
    getTrimmedCanvas: () => getTrimmedSignatureCanvas(canvasRef.current),
    toData: () => (padRef.current ? padRef.current.toData() : []),
    fromData: (data) => {
      if (padRef.current && Array.isArray(data)) {
        padRef.current.fromData(data);
      }
    },
  }), []);

  return <canvas ref={canvasRef} {...canvasProps} />;
});

SignaturePadCanvas.displayName = 'SignaturePadCanvas';

export default SignaturePadCanvas;
