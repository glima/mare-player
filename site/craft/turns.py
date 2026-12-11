# SPDX-License-Identifier: GPL-3.0-only
"""Turns in space, as 3×3 matrices and as quaternions (x, y, z, w, the
order glTF keeps them in)."""

from __future__ import annotations

import numpy as np


def about(axis, angle: float) -> np.ndarray:
    """The turn by `angle`, in radians, about `axis`."""
    x, y, z = np.asarray(axis, float) / np.linalg.norm(axis)
    cross = np.array([[0, -z, y], [z, 0, -x], [-y, x, 0]])
    return np.eye(3) + np.sin(angle) * cross + (1 - np.cos(angle)) * cross @ cross


def between(start, end) -> np.ndarray:
    """The least turn that takes the direction `start` to the direction
    `end`."""
    start, end = np.asarray(start, float), np.asarray(end, float)
    start, end = start / np.linalg.norm(start), end / np.linalg.norm(end)
    axis = np.cross(start, end)
    if np.linalg.norm(axis) < 1e-9:
        if start @ end > 0:
            return np.eye(3)
        # Straight back: half a turn, about anything square to it.
        axis = np.cross(start, [1, 0, 0] if abs(start[0]) < 0.9 else [0, 1, 0])
    return about(axis, np.arctan2(np.linalg.norm(np.cross(start, end)), start @ end))


def matrix(q) -> np.ndarray:
    """A quaternion as a matrix."""
    x, y, z, w = q
    return np.array([
        [1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
        [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
        [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)],
    ])


def quaternion(m: np.ndarray) -> np.ndarray:
    """A matrix as a quaternion."""
    trace = m[0, 0] + m[1, 1] + m[2, 2]
    if trace > 0:
        s = np.sqrt(trace + 1) * 2
        q = [(m[2, 1] - m[1, 2]) / s, (m[0, 2] - m[2, 0]) / s, (m[1, 0] - m[0, 1]) / s, s / 4]
    elif m[0, 0] > m[1, 1] and m[0, 0] > m[2, 2]:
        s = np.sqrt(1 + m[0, 0] - m[1, 1] - m[2, 2]) * 2
        q = [s / 4, (m[0, 1] + m[1, 0]) / s, (m[0, 2] + m[2, 0]) / s, (m[2, 1] - m[1, 2]) / s]
    elif m[1, 1] > m[2, 2]:
        s = np.sqrt(1 + m[1, 1] - m[0, 0] - m[2, 2]) * 2
        q = [(m[0, 1] + m[1, 0]) / s, s / 4, (m[1, 2] + m[2, 1]) / s, (m[0, 2] - m[2, 0]) / s]
    else:
        s = np.sqrt(1 + m[2, 2] - m[0, 0] - m[1, 1]) * 2
        q = [(m[0, 2] + m[2, 0]) / s, (m[1, 2] + m[2, 1]) / s, s / 4, (m[1, 0] - m[0, 1]) / s]
    q = np.array(q)
    return q / np.linalg.norm(q)


def blend(a: np.ndarray, b: np.ndarray, part: float) -> np.ndarray:
    """The turn `part` of the way from `a` to `b`, by the shorter way
    round: quaternions."""
    cosine = float(a @ b)
    if cosine < 0:
        b, cosine = -b, -cosine
    if cosine > 0.9995:
        q = a + part * (b - a)
        return q / np.linalg.norm(q)
    angle = np.arccos(cosine)
    return (np.sin((1 - part) * angle) * a + np.sin(part * angle) * b) / np.sin(angle)
