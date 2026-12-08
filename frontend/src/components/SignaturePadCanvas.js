import React, { forwardRef, useEffect, useImperativeHandle, useRef } from 'react';
import SignaturePad from 'signature_pad';

function getTrimmedSignatureCanvas(sourceCanvas) {
  if (!sourceCanvas) return null;
  const ctx = sourceCanvas.getContext('2d');
  if (!ctx) return sourceCanvas;

  const { width, height } = sourceCanvas;
  if (width === 0 || height === 0) return sourceCanvas;

  const imageData = ctx.getImageData(0, 0, width, height);
  const { data } = imageData;

  let minX = width;
  let minY = height;
  let maxX = -1;
  let maxY = -1;

  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const alpha = data[(y * width + x) * 4 + 3];
      if (alpha > 0) {
        if (x < minX) minX = x;
        if (x > maxX) maxX = x;
        if (y < minY) minY = y;
        if (y > maxY) maxY = y;
      }
    }
  }

  if (maxX < minX || maxY < minY) {
    return sourceCanvas;
  }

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
